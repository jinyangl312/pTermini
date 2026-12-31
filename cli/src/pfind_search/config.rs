use super::{DEFAULT_FIND, ENZYME, Result, engine_path};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Section {
    name: String,
    entries: Vec<(String, String)>,
}

pub(super) struct Template(Vec<Section>);

impl Template {
    pub(super) fn load_search(path: &Path) -> Result<(Self, bool)> {
        let sidecar = match fs::symlink_metadata(path) {
            Ok(_) => Some(fs::read(path)?),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(err.into()),
        };
        let bytes = sidecar.as_deref().unwrap_or(DEFAULT_FIND);
        if bytes.contains(&0) {
            return Err("Unexpected NUL in pFind template".into());
        }
        let find = Self::parse(bytes)?;
        for key in ["thread", "activation_type"] {
            if find.value("param", key)?.is_empty() {
                return Err(format!("Empty [param] {key}").into());
            }
        }
        for key in ["selectmod", "fixmod"] {
            find.value("param", key)?;
        }
        for key in ["modpath", "fastapath", "outputpath", "outputname"] {
            find.value("file", key)?;
        }
        for key in ["msmsnum", "msmspath1", "msmstype"] {
            find.value("datalist", key)?;
        }
        let enzyme = find.value("param", "enzyme")?;
        if enzyme.split_whitespace().ne(ENZYME.split_whitespace()) {
            return Err(format!("pFind enzyme must match the importer: {ENZYME}").into());
        }
        let auto_rev = match find.optional("file", "auto_rev") {
            None | Some("1") => true,
            Some("0") => false,
            _ => return Err("Invalid pFind auto_rev".into()),
        };
        if sidecar.is_some() {
            eprintln!("pFind template: {}", path.display());
        } else {
            eprintln!(
                "pFind template: embedded default ({} not found)",
                path.display()
            );
        }
        Ok((find, auto_rev))
    }

    pub(super) fn load(path: &Path) -> Result<Self> {
        let bytes = fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
        Self::parse(&bytes).map_err(|err| format!("{}: {err}", path.display()).into())
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut sections = Vec::<Section>::new();
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        for line in bytes.split(|&byte| byte == b'\n') {
            let line = line.trim_ascii();
            if line.is_empty() || matches!(line[0], b'#' | b';') {
                continue;
            }
            let text = std::str::from_utf8(line)?;
            if let Some(name) = text
                .strip_prefix('[')
                .and_then(|part| part.strip_suffix(']'))
            {
                if name.trim().is_empty() || name.contains(['[', ']']) {
                    return Err("Invalid template section".into());
                }
                if sections
                    .iter()
                    .any(|item| item.name.eq_ignore_ascii_case(name))
                {
                    return Err(format!("Duplicate [{name}]").into());
                }
                sections.push(Section {
                    name: name.to_owned(),
                    ..Section::default()
                });
                continue;
            }
            let (key, value) = text.split_once('=').ok_or("Invalid pFind template line")?;
            let section = sections.last_mut().ok_or("Missing template section")?;
            let key = key.trim();
            if key.is_empty() || key.starts_with('[') {
                return Err("Invalid template key".into());
            }
            if section
                .entries
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(key))
            {
                return Err(format!("Duplicate {key}").into());
            }
            section
                .entries
                .push((key.to_owned(), value.trim().to_owned()));
        }
        Ok(Self(sections))
    }

    pub(super) fn optional(&self, section: &str, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|item| item.name.eq_ignore_ascii_case(section))?
            .entries
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }

    pub(super) fn value(&self, section: &str, key: &str) -> Result<&str> {
        self.optional(section, key)
            .ok_or_else(|| format!("Missing [{section}] {key} in pFind template").into())
    }

    fn section(&mut self, section: &str) -> Result<&mut Section> {
        self.0
            .iter_mut()
            .find(|item| item.name.eq_ignore_ascii_case(section))
            .ok_or_else(|| format!("Missing [{section}] in pFind template").into())
    }

    pub(super) fn set(&mut self, section: &str, key: &str, value: &str) -> Result<()> {
        let entry = self
            .section(section)?
            .entries
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .ok_or_else(|| format!("Missing [{section}] {key} in pFind template"))?;
        entry.1 = value.to_owned();
        Ok(())
    }

    pub(super) fn redirect(&mut self, key: &str, value: &str) {
        for (name, current) in self.0.iter_mut().flat_map(|item| &mut item.entries) {
            if name.eq_ignore_ascii_case(key) {
                *current = value.to_owned();
            }
        }
    }

    pub(super) fn inputs(&mut self, section: &str, prefix: &str, files: &[PathBuf]) -> Result<()> {
        let count = format!("{prefix}num");
        let path = format!("{prefix}path");
        self.set(section, &count, &files.len().to_string())?;
        let entries = &mut self.section(section)?.entries;
        entries.retain(|(name, _)| {
            !name
                .to_ascii_lowercase()
                .strip_prefix(&path)
                .is_some_and(|suffix| suffix.bytes().all(|byte| byte.is_ascii_digit()))
        });
        let start = entries
            .iter()
            .position(|(name, _)| name.eq_ignore_ascii_case(&count))
            .unwrap()
            + 1;
        for (index, file) in files.iter().enumerate() {
            entries.insert(
                start + index,
                (
                    format!("{path}{}", index + 1),
                    engine_path(file)?.to_owned(),
                ),
            );
        }
        Ok(())
    }

    pub(super) fn write(&self, path: &Path) -> Result<()> {
        let mut text = String::new();
        for section in &self.0 {
            text.push_str(&format!("[{}]\r\n", section.name));
            for (key, value) in &section.entries {
                text.push_str(&format!("{key}={value}\r\n"));
            }
            text.push_str("\r\n");
        }
        fs::write(path, text)?;
        Ok(())
    }
}
