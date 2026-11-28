use super::catalog::{CATALOG, CONFIGURATION, TEMPLATE, Catalog};
use super::game::Active;
use super::producers::Producer;
use super::super::guest_io::{json,write};
use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::output::{CliOutput,OutputFormat};
use crate::cli::source::{CoreProjectArgs,CoreProjectCommand,CoreProjectSelectionArgs};
use crate::container_build::disk;
use crate::source_projection::native_project_target::native_tool_java_major;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use eyre::{Result,ensure,eyre};
use facet::Facet;
use facet_value::Value;
use std::fs;
use std::path::{Path,PathBuf};
use std::time::Instant;
use walkdir::WalkDir;

const STATE:&str="agent-state.json";

#[derive(Facet)]
pub(super) struct History {
    pub argv: Vec<String>, pub exit_code:i32, pub seconds:f64, pub log:PathBuf,
}
#[derive(Facet)]
pub(super) struct State {
    schema:String, pub projection:String,pub base_projection:String,pub target:String,java_major:u16,
    #[facet(default)] pub tool_java_major:u32,
    pub generated:bool, pub built:bool,runtime_validated:bool, pub operations:Vec<History>,
    #[facet(default,skip_serializing_if=Option::is_none)] pub active:Option<bool>,
    #[facet(default,skip_serializing_if=Option::is_none)] pub managed:Option<Active>,
    #[facet(default,skip_serializing_if=Option::is_none)] pub dependency_snapshot:Option<Value>,
    #[facet(default,skip_serializing_if=Option::is_none)] pub producer_receipts:Option<Vec<Producer>>,
    #[facet(default,skip_serializing_if=Option::is_none)] pub launch_completed:Option<bool>,
}
impl State {
    pub fn save(&self, root:&Path)->Result<()>{write(&root.join(STATE),self)}
    pub fn load(root:&Path)->Result<Self>{
        let state:Self=json(&root.join(STATE),8*1024*1024)?;
        ensure!(state.schema=="sfm:agent_session@1","unsupported support session");
        crate::source_projection::projection_name::ProjectionName::parse(&state.projection)?;
        Ok(state)
    }
    pub fn output(self,ok:bool)->CliOutput{
        CliOutput::facet_with_status(self,if ok {0} else {2})
    }
}
pub(super) fn valid_id(value:&str)->Result<()>{
    ensure!(!value.is_empty() && value.len()<=64 && value.as_bytes()[0].is_ascii_alphanumeric()
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'_'|b'-')), "invalid support session or derivative name");
    Ok(())
}
pub(super) fn directory(path:&Path)->Result<()> {
    fs::create_dir_all(path)?;
    ensure!(fs::symlink_metadata(path)?.is_dir(),"unsafe session directory {}",path.display());Ok(())
}
fn copy_tree(source:&Path,dest:&Path,token:&CancellationToken)->Result<()>{
    for entry in WalkDir::new(source).follow_links(false){
        token.bail_if_cancelled()?;
        let entry=entry?;
        let target=dest.join(entry.path().strip_prefix(source)?);
        if entry.file_type().is_dir(){fs::create_dir(&target)?;}
        else {ensure!(entry.file_type().is_file(),"unexpected template entry {}",entry.path().display());fs::copy(entry.path(),target)?;}
    }
    Ok(())
}

pub(super) fn select(source:&Path,root:&Path,mut catalog:Catalog,base:&str,derivative:Option<(&str,Vec<String>)>,
    token:&CancellationToken,homes:&InvocationHomes)->Result<CliOutput>{
    let mut definition=catalog.document.projections.0.get(base).cloned().ok_or_else(||eyre!("unknown projection {base}"))?;
    let recipe=catalog.target(&definition)?;
    let target=recipe.target.clone();
    let java_major=recipe.platform.java_major;
    let tool_java_major=native_tool_java_major(&target,&definition.minecraft_version,java_major)?;
    let projection=if let Some((name,features))=derivative{
        valid_id(name)?;
        let key=format!("agent-{name}/mc-{target}");
        ensure!(!catalog.document.projections.0.contains_key(&key),"derivative projection already exists");
        definition.features.extend(features);
        definition.features.sort();
        definition.features.dedup();
        definition.environment=ProjectionEnvironment::Dev;
        definition.oracle=None;
        definition.feature_flags(&catalog.document.features)?;
        catalog.document.projections.0.insert(key.clone(),definition);
        key
    }else{base.to_owned()};
    disk::check(root,8*1024*1024*1024)?;
    ensure!(!root.try_exists()?,"session already exists; select a fresh id");
    // Publish a complete private checkout before running the projection sync.
    let stage=tempfile::Builder::new().prefix(".creating-").tempdir_in(root.parent().ok_or_else(||eyre!("missing session parent"))?)?;
    let checkout=stage.path();
    fs::create_dir(checkout.join(".home"))?;
    fs::create_dir_all(checkout.join("platform/minecraft"))?;
    copy_tree(&source.join(TEMPLATE),&checkout.join(TEMPLATE),token)?;
    copy_tree(&source.join(CONFIGURATION),&checkout.join(CONFIGURATION),token)?;
    write(&checkout.join(CATALOG),&catalog.document)?;
    let mut ignore=String::from("/.home/\n/agent-*\n");
    for (key,entry) in &catalog.document.projections.0 {
        if entry.environment==ProjectionEnvironment::Dev {ignore.push_str(&format!("/platform/minecraft/projections/{key}/\n"));}
    }
    fs::write(checkout.join(".gitignore"),ignore)?;
    drop(gix::init(checkout)?);
    let mut state=State{schema:"sfm:agent_session@1".into(),projection:projection.clone(),base_projection:base.into(),java_major,target,tool_java_major,
        generated:false,built:false,runtime_validated:false,operations:Vec::new(),active:None,managed:None,dependency_snapshot:None,producer_receipts:None,launch_completed:None};
    state.save(checkout)?;
    fs::rename(checkout,root)?;
    let started=Instant::now();
    let result=CoreProjectArgs{command:CoreProjectCommand::Sync(CoreProjectSelectionArgs{repo_root:Some(root.into()),projection:projection.clone()})}.invoke_in(token,root,homes);
    let log=root.join("agent-generate.log");
    let (code,body)=match result{
        Ok(out)=>(i32::from(out.exit_code()),out.render(Some(OutputFormat::Json),false)?.unwrap_or_default()),
        Err(err)=>(2,format!("{err:#}")),
    };
    fs::write(&log,body)?;
    state.operations.push(History{argv:vec!["source".into(),"project".into(),"sync".into(),"--projection".into(),projection],exit_code:code,seconds:started.elapsed().as_secs_f64(),log});
    state.generated=code==0;
    state.save(root)?;
    Ok(state.output(code==0))
}
