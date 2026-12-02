use super::class_constant::ClassConstant;
use super::class_file_bytes::read_u16;
use eyre::Result;

#[derive(Debug)]
pub(in crate::jar_build::engine) struct ParsedClassConstantPool {
    entries: Vec<ClassConstant>,
    pub(in crate::jar_build::engine) after_constant_pool: usize,
}

impl ParsedClassConstantPool {
    pub(super) fn utf8(&self, index: u16) -> Option<&str> {
        match self.entries.get(index as usize)? {
            ClassConstant::Utf8(value) => Some(value.as_str()),
            ClassConstant::Other | ClassConstant::Class { .. } => None,
        }
    }

    pub(in crate::jar_build::engine) fn class_name(&self, index: u16) -> Option<&str> {
        let ClassConstant::Class { name_index } = self.entries.get(index as usize)? else {
            return None;
        };
        self.utf8(*name_index)
    }
}

pub(in crate::jar_build::engine) fn parse_class_constant_pool(
    bytes: &[u8],
) -> Result<ParsedClassConstantPool> {
    let constant_pool_count = read_u16(bytes, 8)? as usize;
    let mut entries = Vec::with_capacity(constant_pool_count);
    entries.push(ClassConstant::Other);
    let mut cursor = 10;
    let mut index = 1;

    while index < constant_pool_count {
        let tag = *bytes
            .get(cursor)
            .ok_or_else(|| eyre::eyre!("Class constant pool is truncated"))?;
        cursor += 1;
        match tag {
            1 => {
                let length = read_u16(bytes, cursor)? as usize;
                cursor += 2;
                let end = cursor
                    .checked_add(length)
                    .ok_or_else(|| eyre::eyre!("Utf8 constant length overflow"))?;
                if end > bytes.len() {
                    eyre::bail!("Utf8 constant extends past end of class file");
                }
                let value = String::from_utf8_lossy(&bytes[cursor..end]).into_owned();
                entries.push(ClassConstant::Utf8(value));
                cursor = end;
            }
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => {
                cursor += 4;
                entries.push(ClassConstant::Other);
            }
            5 | 6 => {
                cursor += 8;
                entries.push(ClassConstant::Other);
                entries.push(ClassConstant::Other);
                index += 1;
            }
            7 => {
                let name_index = read_u16(bytes, cursor)?;
                cursor += 2;
                entries.push(ClassConstant::Class { name_index });
            }
            8 | 16 | 19 | 20 => {
                cursor += 2;
                entries.push(ClassConstant::Other);
            }
            15 => {
                cursor += 3;
                entries.push(ClassConstant::Other);
            }
            _ => {
                eyre::bail!("Unsupported class constant pool tag {tag}");
            }
        }
        if cursor > bytes.len() {
            eyre::bail!("Class constant pool extends past end of file");
        }
        index += 1;
    }

    Ok(ParsedClassConstantPool {
        entries,
        after_constant_pool: cursor,
    })
}
