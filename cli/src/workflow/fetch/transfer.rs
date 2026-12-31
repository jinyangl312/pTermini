use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub(in crate::workflow) enum Failure {
    Curl(i32),
    Http(u16, Option<u64>),
    Invalid(String),
}

impl Failure {
    pub(super) fn delay(&self, retries: u32) -> Option<u64> {
        let minimum = match self {
            Self::Curl(5 | 6 | 7 | 16 | 18 | 28 | 52 | 55 | 56 | 92) => 0,
            Self::Http(408 | 429 | 500..=599, seconds) => seconds.unwrap_or(0),
            _ => return None,
        };
        Some(minimum.max(1 << retries))
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => formatter.write_str(reason),
            Self::Http(status, _) => write!(formatter, "UniProt HTTP {status}"),
            Self::Curl(code) => {
                let reason = match code {
                    5 | 6 => "name resolution failed",
                    7 => "connection failed",
                    28 => "timeout",
                    16 | 18 | 52 | 55 | 56 | 92 => "interrupted or incomplete transfer",
                    35 | 51 | 58 | 60 | 77 | 83 | 90 | 91 => "TLS or certificate failure",
                    _ => "HTTPS transfer failed",
                };
                write!(formatter, "curl {code}: {reason}")
            }
        }
    }
}

fn http_date(value: &str) -> Option<u64> {
    let mut fields = value.split_ascii_whitespace();
    fields.next()?.strip_suffix(',')?;
    let day = fields.next()?.parse::<u64>().ok()?;
    let month = fields.next()?;
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = months.iter().position(|&name| name == month)?;
    let year = fields.next()?.parse::<u64>().ok()?;
    let mut time = fields.next()?.split(':');
    let hour = time.next()?.parse::<u64>().ok()?;
    let minute = time.next()?.parse::<u64>().ok()?;
    let second = time.next()?.parse::<u64>().ok()?;
    if !(1970..=9999).contains(&year)
        || hour >= 24
        || minute >= 60
        || second >= 60
        || time.next().is_some()
        || fields.next()? != "GMT"
        || fields.next().is_some()
    {
        return None;
    }
    let leaps = |last: u64| last / 4 - last / 100 + last / 400;
    let mut days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    days[1] += leaps(year) - leaps(year - 1);
    if day == 0 || day > days[month] {
        return None;
    }
    let elapsed = (year - 1970) * 365 + leaps(year - 1) - leaps(1969)
        + days[..month].iter().sum::<u64>()
        + day
        - 1;
    Some(elapsed * 86400 + hour * 3600 + minute * 60 + second)
}

fn retry_after(headers: &[u8]) -> Option<u64> {
    let mut retry = None;
    let mut date = None;
    for line in headers.split(|byte| *byte == b'\n') {
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.eq_ignore_ascii_case("retry-after") {
            let value = value.trim();
            if let Ok(seconds) = value.parse::<u64>() {
                return Some(seconds);
            }
            retry = http_date(value);
        } else if key.eq_ignore_ascii_case("date") {
            date = http_date(value.trim());
        }
    }
    let target = retry?;
    let now = date.or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|duration| duration.as_secs())
    })?;
    Some(target.saturating_sub(now))
}

pub(super) fn http_body(response: &[u8]) -> Result<&[u8], Failure> {
    let malformed = || Failure::Invalid("Missing or malformed UniProt HTTP status".into());
    let split = response
        .iter()
        .rposition(|byte| *byte == b'\n')
        .ok_or_else(malformed)?;
    let status = &response[split + 1..];
    if status.len() != 3 || !status.iter().all(u8::is_ascii_digit) {
        return Err(malformed());
    }
    let status = std::str::from_utf8(status)
        .ok()
        .and_then(|code| code.parse().ok())
        .ok_or_else(malformed)?;
    let mut body = &response[..split];
    let headers = loop {
        let end = body
            .windows(4)
            .position(|part| part == b"\r\n\r\n")
            .map(|pos| pos + 4)
            .or_else(|| {
                body.windows(2)
                    .position(|part| part == b"\n\n")
                    .map(|pos| pos + 2)
            })
            .ok_or_else(malformed)?;
        let (block, rest) = body.split_at(end);
        let first = block
            .split(|byte| *byte == b'\n')
            .next()
            .ok_or_else(malformed)?;
        let line = std::str::from_utf8(first).map_err(|_| malformed())?;
        let mut fields = line.split_ascii_whitespace();
        if !fields
            .next()
            .is_some_and(|protocol| protocol.starts_with("HTTP/"))
        {
            return Err(malformed());
        }
        let code: u16 = fields
            .next()
            .ok_or_else(malformed)?
            .parse()
            .map_err(|_| malformed())?;
        body = rest;
        if (100..200).contains(&code)
            || (code == 200
                && line
                    .trim_end()
                    .to_ascii_lowercase()
                    .ends_with(" connection established"))
        {
            continue;
        }
        if code != status {
            return Err(malformed());
        }
        break block;
    };
    if status != 200 {
        return Err(Failure::Http(status, retry_after(headers)));
    }
    Ok(body)
}
