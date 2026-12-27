//! Strict SemVer 2.0.0 parser and comparator for release version checks.

use crate::types::UpdateError;
use std::cmp::Ordering;
use std::fmt;

/// One dot-separated identifier inside a SemVer prerelease suffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreIdent {
    Numeric(u64),
    AlphaNum(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (PreIdent::Numeric(a), PreIdent::Numeric(b)) => a.cmp(b),
            // SemVer 2.0.0 §11.4.3: numeric identifiers always have lower precedence than non-numeric.
            (PreIdent::Numeric(_), PreIdent::AlphaNum(_)) => Ordering::Less,
            (PreIdent::AlphaNum(_), PreIdent::Numeric(_)) => Ordering::Greater,
            (PreIdent::AlphaNum(a), PreIdent::AlphaNum(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for PreIdent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PreIdent::Numeric(n) => write!(f, "{n}"),
            PreIdent::AlphaNum(s) => f.write_str(s),
        }
    }
}

/// Parsed SemVer 2.0.0 version (build metadata ignored for precedence).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<PreIdent>,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // SemVer 2.0.0 §11.3: a normal version has higher precedence than a pre-release.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(other.pre.iter()) {
                        let ord = a.cmp(b);
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            f.write_str("-")?;
            for (idx, ident) in self.pre.iter().enumerate() {
                if idx > 0 {
                    f.write_str(".")?;
                }
                write!(f, "{ident}")?;
            }
        }
        Ok(())
    }
}

fn parse_numeric_core(part: &str, raw: &str) -> Result<u64, UpdateError> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(UpdateError::InvalidVersion(raw.to_string()));
    }
    if part.len() > 1 && part.starts_with('0') {
        return Err(UpdateError::InvalidVersion(raw.to_string()));
    }
    part.parse::<u64>()
        .map_err(|_| UpdateError::InvalidVersion(raw.to_string()))
}

/// Strip an optional leading `'v'` or `'V'` and whitespace.
pub fn normalize_version(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
        .to_string()
}

/// Strictly parse a SemVer 2.0.0 string (accepting an optional leading `v`).
pub fn parse_semver(raw: &str) -> Result<SemVer, UpdateError> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if stripped.is_empty() {
        return Err(UpdateError::InvalidVersion(raw.to_string()));
    }

    // Strip optional build metadata (`+...`) after validating it is non-empty and legal.
    let without_build = match stripped.split_once('+') {
        Some((before, build)) => {
            if build.is_empty()
                || build.split('.').any(|seg| {
                    seg.is_empty()
                        || !seg
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            {
                return Err(UpdateError::InvalidVersion(raw.to_string()));
            }
            before
        }
        None => stripped,
    };

    let (core, pre_raw) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };

    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return Err(UpdateError::InvalidVersion(raw.to_string()));
    }

    let major = parse_numeric_core(parts[0], raw)?;
    let minor = parse_numeric_core(parts[1], raw)?;
    let patch = parse_numeric_core(parts[2], raw)?;

    let mut pre = Vec::new();
    if let Some(pre_str) = pre_raw {
        if pre_str.is_empty() {
            return Err(UpdateError::InvalidVersion(raw.to_string()));
        }
        for ident in pre_str.split('.') {
            if ident.is_empty()
                || !ident
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err(UpdateError::InvalidVersion(raw.to_string()));
            }
            if ident.bytes().all(|b| b.is_ascii_digit()) {
                if ident.len() > 1 && ident.starts_with('0') {
                    return Err(UpdateError::InvalidVersion(raw.to_string()));
                }
                let n = ident
                    .parse::<u64>()
                    .map_err(|_| UpdateError::InvalidVersion(raw.to_string()))?;
                pre.push(PreIdent::Numeric(n));
            } else {
                pre.push(PreIdent::AlphaNum(ident.to_string()));
            }
        }
    }

    Ok(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

/// Return `Ok(true)` strictly when `remote > current` under SemVer 2.0.0 rules.
pub fn is_newer_version(current: &str, remote: &str) -> Result<bool, UpdateError> {
    let cur = parse_semver(current)?;
    let rem = parse_semver(remote)?;
    Ok(rem > cur)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_orders_semver_with_v_prefix_prerelease_and_build() {
        assert!(is_newer_version("0.1.0", "v0.1.1").unwrap());
        assert!(is_newer_version("v0.1.9", "0.2.0").unwrap());
        assert!(!is_newer_version("0.2.0", "0.2.0").unwrap());
        assert!(!is_newer_version("0.2.0", "0.1.9").unwrap());

        // Prerelease precedence rules
        assert!(is_newer_version("0.2.0-alpha.1", "0.2.0-alpha.2").unwrap());
        assert!(is_newer_version("0.2.0-alpha.2", "0.2.0-alpha.10").unwrap());
        assert!(is_newer_version("0.2.0-alpha.10", "0.2.0-beta.1").unwrap());
        assert!(is_newer_version("0.2.0-rc.1", "0.2.0").unwrap());
        assert!(!is_newer_version("0.2.0", "0.2.0-rc.1").unwrap());

        // Build metadata does not affect precedence
        assert!(!is_newer_version("0.2.0+build.1", "0.2.0+build.2").unwrap());
    }

    #[test]
    fn rejects_invalid_semver_strings() {
        for bad in ["", "1.2", "1.2.3.4", "01.2.3", "1.2.3-", "1.2.3+", "vv1.0.0", "abc"] {
            assert!(parse_semver(bad).is_err(), "expected invalid semver: {bad}");
        }
    }
}
