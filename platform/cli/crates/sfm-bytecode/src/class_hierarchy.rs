use crate::ByteCursor;
use crate::ConstantPool;
use crate::JarArchive;
use eyre::Context as _;
use eyre::Result;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::path::Path;

const CLASS_MAGIC: u32 = 0xCAFE_BABE;
const ACC_INTERFACE: u16 = 0x0200;

struct ScannedClass {
    name: String,
    is_interface: bool,
    parents: Vec<String>,
    fields: BTreeSet<String>,
    methods: BTreeMap<(String, String), u16>,
}

/// Fast in-memory JVM class inheritance and member-declaration index, built via header-only
/// scanning (skipping `Code` bodies and all attribute payloads in O(1) cursor skips).
#[derive(Debug, Default, Clone)]
pub struct ClassHierarchy {
    parents: BTreeMap<String, Vec<String>>,
    interfaces: BTreeSet<String>,
    declared_fields: BTreeMap<String, BTreeSet<String>>,
    declared_methods: BTreeMap<String, BTreeMap<(String, String), u16>>,
}

impl ClassHierarchy {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Scans the header, super/interfaces, and declared field/method headers of one `.class` payload.
    ///
    /// # Errors
    /// Returns an error if the class header or constant pool is malformed.
    pub fn add_class_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        if let Some(scanned) = scan_class(bytes)? {
            self.merge_scanned(scanned);
        }
        Ok(())
    }

    /// Scans all `.class` entries in `archive` in parallel and merges their inheritance edges.
    ///
    /// # Errors
    /// Returns an error if any `.class` entry has a malformed header.
    pub fn add_archive(&mut self, archive: &JarArchive) -> Result<()> {
        let scanned: Vec<Result<Option<ScannedClass>>> = archive
            .entries
            .par_iter()
            .filter(|entry| has_class_extension(&entry.name))
            .map(|entry| scan_class(&entry.bytes))
            .collect();
        for item in scanned {
            if let Some(cls) = item? {
                self.merge_scanned(cls);
            }
        }
        Ok(())
    }

    /// Reads and scans all `.class` entries across `jar_paths` in parallel.
    ///
    /// # Errors
    /// Returns an error if an existing JAR cannot be read or contains malformed class headers.
    pub fn add_jar_paths(&mut self, jar_paths: &[&Path]) -> Result<()> {
        let per_jar: Vec<Result<Vec<ScannedClass>>> = jar_paths
            .par_iter()
            .filter(|path| path.is_file())
            .map(|path| {
                let archive = JarArchive::read_from_path(path)?;
                let mut rows = Vec::new();
                for entry in &archive.entries {
                    if has_class_extension(&entry.name)
                        && let Some(row) = scan_class(&entry.bytes)?
                    {
                        rows.push(row);
                    }
                }
                Ok(rows)
            })
            .collect();
        for rows in per_jar {
            for cls in rows? {
                self.merge_scanned(cls);
            }
        }
        Ok(())
    }

    fn merge_scanned(&mut self, cls: ScannedClass) {
        if cls.is_interface {
            self.interfaces.insert(cls.name.clone());
        }
        self.parents.entry(cls.name.clone()).or_insert(cls.parents);
        self.declared_fields
            .entry(cls.name.clone())
            .or_insert(cls.fields);
        self.declared_methods.entry(cls.name).or_insert(cls.methods);
    }

    /// Inserts a synthetic inheritance edge directly (primarily useful in unit tests).
    pub fn insert_parents(&mut self, internal_name: String, parents: Vec<String>) {
        self.parents.insert(internal_name, parents);
    }

    /// Returns `true` if `internal_name` was scanned with `ACC_INTERFACE`.
    #[must_use]
    pub fn is_interface(&self, internal_name: &str) -> bool {
        self.interfaces.contains(internal_name)
    }

    /// Returns `true` if `internal_name` directly declares a field named `field_name`.
    #[must_use]
    pub fn declares_field(&self, internal_name: &str, field_name: &str) -> bool {
        self.declared_fields
            .get(internal_name)
            .is_some_and(|fields| fields.contains(field_name))
    }

    /// Returns the access flags of a method directly declared on `internal_name`, if known.
    #[must_use]
    pub fn declared_method_access(
        &self,
        internal_name: &str,
        name: &str,
        descriptor: &str,
    ) -> Option<u16> {
        self.declared_methods
            .get(internal_name)?
            .get(&(name.to_owned(), descriptor.to_owned()))
            .copied()
    }

    /// Returns direct superclass and interface names for `internal_name`, if known.
    #[must_use]
    pub fn direct_parents(&self, internal_name: &str) -> &[String] {
        self.parents.get(internal_name).map_or(&[], Vec::as_slice)
    }

    /// Returns all transitive ancestors of `internal_name` in deterministic breadth-first order
    /// (excluding `internal_name` itself).
    #[must_use]
    pub fn ancestors<'a>(&'a self, internal_name: &str) -> Vec<&'a str> {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        let mut result = Vec::new();

        if let Some(direct) = self.parents.get(internal_name) {
            for parent in direct {
                if visited.insert(parent.as_str()) {
                    queue.push_back(parent.as_str());
                }
            }
        }

        while let Some(current) = queue.pop_front() {
            result.push(current);
            if let Some(next_parents) = self.parents.get(current) {
                for parent in next_parents {
                    if visited.insert(parent.as_str()) {
                        queue.push_back(parent.as_str());
                    }
                }
            }
        }
        result
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.parents.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parents.is_empty()
    }
}

fn scan_class(bytes: &[u8]) -> Result<Option<ScannedClass>> {
    if bytes.len() < 10 {
        return Ok(None);
    }
    let mut cursor = ByteCursor::new(bytes);
    if cursor.read_u32()? != CLASS_MAGIC {
        return Ok(None);
    }
    let _minor = cursor.read_u16()?;
    let _major = cursor.read_u16()?;
    let pool = ConstantPool::parse(&mut cursor)?;
    let access_flags = cursor.read_u16()?;
    let this_class = cursor.read_u16()?;
    let super_class = cursor.read_u16()?;
    let iface_count = usize::from(cursor.read_u16()?);

    let Some(this_name) = pool.class_name(this_class) else {
        return Ok(None);
    };
    let mut parents = Vec::with_capacity(iface_count + 1);
    if super_class != 0
        && let Some(super_name) = pool.class_name(super_class)
    {
        parents.push(super_name.to_owned());
    }
    for _ in 0..iface_count {
        let idx = cursor.read_u16()?;
        if let Some(iface_name) = pool.class_name(idx) {
            parents.push(iface_name.to_owned());
        }
    }

    let fields_count = usize::from(cursor.read_u16()?);
    let mut fields = BTreeSet::new();
    for _ in 0..fields_count {
        let _field_access = cursor.read_u16()?;
        let name_idx = cursor.read_u16()?;
        let _desc_idx = cursor.read_u16()?;
        if let Some(name) = pool.utf8_str(name_idx) {
            fields.insert(name.to_owned());
        }
        skip_attributes(&mut cursor)?;
    }

    let methods_count = usize::from(cursor.read_u16()?);
    let mut methods = BTreeMap::new();
    for _ in 0..methods_count {
        let method_access = cursor.read_u16()?;
        let name_idx = cursor.read_u16()?;
        let desc_idx = cursor.read_u16()?;
        if let (Some(name), Some(desc)) = (pool.utf8_str(name_idx), pool.utf8_str(desc_idx)) {
            methods.insert((name.to_owned(), desc.to_owned()), method_access);
        }
        skip_attributes(&mut cursor)?;
    }

    Ok(Some(ScannedClass {
        name: this_name.to_owned(),
        is_interface: (access_flags & ACC_INTERFACE) != 0,
        parents,
        fields,
        methods,
    }))
}

fn skip_attributes(cursor: &mut ByteCursor<'_>) -> Result<()> {
    let attr_count = usize::from(cursor.read_u16()?);
    for _ in 0..attr_count {
        let _name_idx = cursor.read_u16()?;
        let attr_len = usize::try_from(cursor.read_u32()?)
            .wrap_err("Classfile attribute length overflows usize")?;
        let _ = cursor.read_bytes(attr_len)?;
    }
    Ok(())
}

fn has_class_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("class"))
}
