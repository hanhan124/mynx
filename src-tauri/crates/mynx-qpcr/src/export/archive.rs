use mynx_contracts::task::MynxError;
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
const MAX_UNCOMPRESSED_BYTES: u64 = 768 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;

pub(super) fn replace_zip_entries_verified(
    source: &Path,
    output: &Path,
    replacements: &std::collections::BTreeMap<String, Vec<u8>>,
    is_cancelled: &impl Fn() -> bool,
    verify: impl FnOnce(&Path) -> Result<(), MynxError>,
) -> Result<(), MynxError> {
    let source_file = File::open(source).map_err(|error| MynxError::io(error.to_string()))?;
    if source_file
        .metadata()
        .map_err(|error| MynxError::io(error.to_string()))?
        .len()
        > MAX_ARCHIVE_BYTES
    {
        return Err(MynxError::validation(
            "原始仪器文件超过 128 MiB 的写回限制。",
        ));
    }
    let mut archive = ZipArchive::new(source_file)
        .map_err(|error| MynxError::validation(format!("无法读取仪器 ZIP 容器：{error}")))?;
    if archive.len() > MAX_ENTRIES {
        return Err(MynxError::validation("仪器 ZIP 容器条目过多，已拒绝写回。"));
    }
    for entry_name in replacements.keys() {
        if !archive.file_names().any(|name| name == entry_name) {
            return Err(MynxError::validation(format!(
                "原始文件缺少预期条目 {entry_name}，已拒绝写回。"
            )));
        }
    }

    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let suffix = output
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| format!(".{extension}"))
        .unwrap_or_default();
    let mut builder = tempfile::Builder::new();
    if !suffix.is_empty() {
        builder.suffix(&suffix);
    }
    let mut temp = builder
        .tempfile_in(parent)
        .map_err(|error| MynxError::io(error.to_string()))?;
    let mut total = 0_u64;
    {
        let mut writer = ZipWriter::new(temp.as_file_mut());
        for index in 0..archive.len() {
            if is_cancelled() {
                return Err(MynxError::cancelled());
            }
            let raw = archive
                .by_index_raw(index)
                .map_err(|error| MynxError::validation(error.to_string()))?;
            if raw.encrypted() {
                return Err(MynxError::validation(
                    "此仪器 ZIP 容器包含加密条目，Mynx 无法安全写回。",
                ));
            }
            if !supported_compression(raw.compression()) {
                return Err(MynxError::validation(
                    "此仪器 ZIP 容器使用当前不支持的压缩方法，已拒绝写回。",
                ));
            }
            let name = raw.name().to_string();
            let is_dir = raw.is_dir();
            let compression = raw.compression();
            let modified = raw.last_modified().unwrap_or_default();
            let permissions = raw.unix_mode().unwrap_or(0o644);
            drop(raw);

            let data = if let Some(replacement) = replacements.get(&name) {
                replacement.clone()
            } else {
                let mut entry = archive
                    .by_index(index)
                    .map_err(|error| MynxError::validation(error.to_string()))?;
                if entry.size() > MAX_ENTRY_BYTES {
                    return Err(MynxError::validation(format!(
                        "ZIP 条目 {name} 超过解压大小限制，已拒绝写回。"
                    )));
                }
                let mut data = Vec::with_capacity(entry.size() as usize);
                entry
                    .by_ref()
                    .take(MAX_ENTRY_BYTES + 1)
                    .read_to_end(&mut data)
                    .map_err(|error| MynxError::io(error.to_string()))?;
                if data.len() as u64 > MAX_ENTRY_BYTES {
                    return Err(MynxError::validation(format!(
                        "ZIP 条目 {name} 超过解压大小限制，已拒绝写回。"
                    )));
                }
                data
            };
            total = total.saturating_add(data.len() as u64);
            if total > MAX_UNCOMPRESSED_BYTES {
                return Err(MynxError::validation(
                    "仪器 ZIP 容器解压后超过 768 MiB 的写回限制。",
                ));
            }
            let options = SimpleFileOptions::default()
                .compression_method(compression)
                .last_modified_time(modified)
                .unix_permissions(permissions);
            if is_dir {
                writer
                    .add_directory(name, options)
                    .map_err(|error| MynxError::io(error.to_string()))?;
            } else {
                writer
                    .start_file(name, options)
                    .map_err(|error| MynxError::io(error.to_string()))?;
                writer
                    .write_all(&data)
                    .map_err(|error| MynxError::io(error.to_string()))?;
            }
        }
        writer
            .finish()
            .map_err(|error| MynxError::io(error.to_string()))?;
    }
    // Close the source archive before persisting. This also allows Save to
    // replace the selected source file on Windows.
    drop(archive);
    verify(temp.path())?;
    temp.as_file_mut()
        .sync_all()
        .map_err(|error| MynxError::io(error.to_string()))?;
    if is_cancelled() {
        return Err(MynxError::cancelled());
    }
    temp.persist(output)
        .map_err(|error| MynxError::io(format!("保存仪器文件失败：{}", error.error)))?;
    Ok(())
}

pub(super) fn read_zip_entry(source: &Path, entry_name: &str) -> Result<Vec<u8>, MynxError> {
    let file = File::open(source).map_err(|error| MynxError::io(error.to_string()))?;
    if file
        .metadata()
        .map_err(|error| MynxError::io(error.to_string()))?
        .len()
        > MAX_ARCHIVE_BYTES
    {
        return Err(MynxError::validation(
            "原始仪器文件超过 128 MiB 的读取限制。",
        ));
    }
    let mut archive = ZipArchive::new(file)
        .map_err(|error| MynxError::validation(format!("无法读取仪器 ZIP 容器：{error}")))?;
    let mut entry = archive.by_name(entry_name).map_err(|error| {
        MynxError::validation(format!("缺少仪器文件条目 {entry_name}：{error}"))
    })?;
    if entry.encrypted() || entry.size() > MAX_ENTRY_BYTES {
        return Err(MynxError::validation(format!(
            "仪器文件条目 {entry_name} 加密或超过 256 MiB 的读取限制。"
        )));
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry
        .by_ref()
        .take(MAX_ENTRY_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| MynxError::io(error.to_string()))?;
    if bytes.len() as u64 > MAX_ENTRY_BYTES {
        return Err(MynxError::validation(format!(
            "仪器文件条目 {entry_name} 超过 256 MiB 的读取限制。"
        )));
    }
    Ok(bytes)
}

pub(super) fn supported_compression(method: CompressionMethod) -> bool {
    matches!(
        method,
        CompressionMethod::Stored | CompressionMethod::Deflated
    )
}
