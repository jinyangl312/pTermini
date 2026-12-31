use super::{Result, Template};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

struct Entry<'a> {
    name: &'a str,
    body: &'a str,
}

fn entries<'a>(text: &'a str, count_key: &str) -> Result<Vec<Entry<'a>>> {
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with([';', '#']));
    if count_key == "total" && lines.next() != Some("[xlink]") {
        return Err("Expected [xlink] in xlink.ini".into());
    }
    let count = lines
        .next()
        .and_then(|line| line.split_once('='))
        .filter(|(key, _)| key.trim() == count_key)
        .ok_or_else(|| format!("Missing {count_key} in pFind ini"))?
        .1
        .trim()
        .parse::<usize>()?;
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for index in 1..=count {
        let label = lines
            .next()
            .and_then(|line| line.split_once('='))
            .filter(|(key, _)| key.trim() == format!("name{index}"))
            .ok_or_else(|| format!("Expected name{index} in {count_key} table"))?
            .1
            .trim();
        let (name, body) = lines
            .next()
            .and_then(|line| line.split_once('='))
            .ok_or_else(|| format!("Missing definition for {label}"))?;
        let name = name.trim();
        if label.split_whitespace().next() != Some(name) || !seen.insert(name) {
            return Err(format!("Duplicate or mismatched pFind ini entry: {label}").into());
        }
        result.push(Entry { name, body });
    }
    if lines.next().is_some() {
        return Err(format!("Unexpected entries after {count_key}={count}").into());
    }
    Ok(result)
}

fn mass(value: &str) -> Result<f64> {
    value
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .ok_or_else(|| format!("Invalid xlink mass: {value}").into())
}

fn loss(value: &str, stub: &str) -> Result<String> {
    let difference = mass(value)? - mass(stub)?;
    if !difference.is_finite() {
        return Err("Invalid xlink neutral loss".into());
    }
    if value.contains(['e', 'E']) || stub.contains(['e', 'E']) {
        return Ok(difference.to_string());
    }
    let decimals = |text: &str| text.split_once('.').map_or(0, |(_, digits)| digits.len());
    let precision = decimals(value).max(decimals(stub));
    Ok(format!("{difference:.precision$}"))
}

fn modifications(name: &str, body: &str) -> Result<Vec<(String, String)>> {
    let fields: Vec<_> = body.split_whitespace().collect();
    if !matches!(fields.len(), 6 | 8 | 9 | 11) {
        return Err(format!("Invalid xlink definition for {name}").into());
    }
    let sites = fields[0].chars().collect::<BTreeSet<_>>();
    if sites != fields[1].chars().collect() {
        return Err(format!("Asymmetric xlink sites are unsupported for {name}").into());
    }
    let stubs = match fields.get(8..).unwrap_or_default() {
        [] | ["0"] => None,
        ["0", long, short] if mass(long)? == 0.0 && mass(short)? == 0.0 => None,
        ["1", long, short] => Some((*long, *short)),
        _ => return Err(format!("Invalid xlink cleavage fields for {name}").into()),
    };
    let mut result = Vec::new();
    for (kind, index, formula_index) in [("mono", 4, 7), ("loop", 2, 6)] {
        let exact = mass(fields[index])?;
        let average = mass(fields[index + 1])?;
        if exact == 0.0 && average == 0.0 {
            continue;
        }
        if exact == 0.0 || average == 0.0 {
            return Err(format!("Inconsistent zero {kind} mass for {name}").into());
        }
        let losses = match stubs {
            Some((long, short)) => format!(
                "2 {} {} {} {}",
                loss(fields[index], long)?,
                loss(fields[index + 1], long)?,
                loss(fields[index], short)?,
                loss(fields[index + 1], short)?
            ),
            None => "0".to_owned(),
        };
        let formula = fields.get(formula_index).copied().unwrap_or("H(0)");
        for &site in &sites {
            let (suffix, position) = match site {
                '[' => (
                    "ProteinN-term".to_owned(),
                    "ABCDEFGHIJKLMNOPQRSTUVWXYZ PRO_N".to_owned(),
                ),
                'A'..='Z' => (site.to_string(), format!("{site} NORMAL")),
                _ => return Err(format!("Unsupported xlink site: {site}").into()),
            };
            result.push((
                format!("XL_{name}_{kind}[{suffix}]"),
                format!("{position} {exact} {average} {losses} {formula}"),
            ));
        }
    }
    if result.is_empty() {
        return Err(format!("No nonzero mono or loop mass for {name}").into());
    }
    Ok(result)
}

fn matches_definition(old: &str, new: &str) -> bool {
    let old: Vec<_> = old.split_whitespace().collect();
    let new: Vec<_> = new.split_whitespace().collect();
    old.len() == new.len()
        && old.iter().zip(new).all(|(left, right)| {
            *left == right || matches!((mass(left), mass(right)), (Ok(first), Ok(second)) if (first - second).abs() < 1e-8)
        })
}

pub(super) fn load_modifications(path: &Path, name: &str) -> Result<Vec<(String, String)>> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-.+()".contains(&byte))
    {
        return Err(format!("Invalid xlink name: {name:?}").into());
    }
    let text = fs::read_to_string(path)?;
    let linker = entries(&text, "total")?
        .into_iter()
        .find(|entry| entry.name == name)
        .ok_or_else(|| format!("No linker {name} in {}", path.display()))?;
    modifications(name, linker.body)
}

pub(super) fn extend(find: &mut Template, base: &[u8], path: &Path, name: &str) -> Result<Vec<u8>> {
    let selected = load_modifications(path, name)?;
    let fixed = find.value("param", "fixmod")?;
    let mut variable = find.value("param", "selectmod")?.to_owned();
    let text = std::str::from_utf8(base)?;
    let existing = entries(text, "@NUMBER_MODIFICATION")?;
    let mut count = existing.len();
    let mut additions = String::new();
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    for (key, body) in selected {
        if fixed.split(';').any(|entry| entry.trim() == key) {
            return Err(format!("Selected XL modification is fixed: {key}").into());
        }
        if let Some(entry) = existing.iter().find(|entry| entry.name == key) {
            if !matches_definition(entry.body, &body) {
                return Err(format!("Conflicting modification.ini definition: {key}").into());
            }
        } else {
            count += 1;
            additions.push_str(&format!(
                "name{count}={key} 1{newline}{key}={body}{newline}"
            ));
        }
        if !variable.split(';').any(|entry| entry.trim() == key) {
            if !variable.is_empty() && !variable.ends_with(';') {
                variable.push(';');
            }
            variable.push_str(&key);
            variable.push(';');
        }
    }
    find.set("param", "selectmod", &variable)?;
    if additions.is_empty() {
        return Ok(base.to_vec());
    }
    let header = text
        .trim_start_matches('\u{feff}')
        .lines()
        .find(|line| line.trim_start().starts_with("@NUMBER_MODIFICATION"))
        .ok_or("Missing modification.ini header")?;
    let mut table = text.replacen(header, &format!("@NUMBER_MODIFICATION={count}"), 1);
    if !table.ends_with('\n') {
        table.push_str(newline);
    }
    table.push_str(&additions);
    Ok(table.into_bytes())
}
