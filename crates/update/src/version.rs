//! Versiones semánticas simples (`MAYOR.MENOR.PARCHE[-pre]`).

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use crate::UpdateError;

/// Versión semántica con comparación estricta.
///
/// Las pre-versiones (`1.2.0-rc.1`) se ordenan antes que la versión estable.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

impl Version {
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
            pre: None,
        }
    }

    pub fn core(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

impl FromStr for Version {
    type Err = UpdateError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let raw = raw.trim();
        if raw.is_empty() || raw.len() > 64 {
            return Err(UpdateError::InvalidManifest(
                "versión vacía o demasiado larga",
            ));
        }

        let (core, pre) = match raw.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (raw, None),
        };

        if let Some(pre) = pre {
            let valid = !pre.is_empty()
                && pre.split('.').all(|part| {
                    !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                });
            if !valid {
                return Err(UpdateError::InvalidManifest("pre-versión inválida"));
            }
        }

        let mut parts = core.split('.');
        let major = parse_number(parts.next())?;
        let minor = parse_number(parts.next())?;
        let patch = parse_number(parts.next())?;
        if parts.next().is_some() {
            return Err(UpdateError::InvalidManifest(
                "versión con demasiados componentes",
            ));
        }

        Ok(Self {
            major,
            minor,
            patch,
            pre: pre.map(str::to_string),
        })
    }
}

fn parse_number(part: Option<&str>) -> Result<u64, UpdateError> {
    let Some(part) = part else {
        return Err(UpdateError::InvalidManifest("versión incompleta"));
    };
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(UpdateError::InvalidManifest(
            "versión con componente no numérico",
        ));
    }
    part.parse::<u64>()
        .map_err(|_| UpdateError::InvalidManifest("versión fuera de rango"))
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    for (pa, pb) in a.split('.').zip(b.split('.')) {
        let ordering = match (pa.parse::<u64>(), pb.parse::<u64>()) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => pa.cmp(pb),
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    a.split('.').count().cmp(&b.split('.').count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_release_triples() {
        let parse = |raw: &str| raw.parse::<Version>().unwrap();
        assert!(parse("1.1.0") > parse("1.0.7"));
        assert!(parse("1.10.0") > parse("1.9.9"));
        assert!(parse("2.0.0") > parse("1.99.99"));
        assert_eq!(parse("1.0.7"), parse("1.0.7"));
    }

    #[test]
    fn prerelease_sorts_before_stable() {
        let parse = |raw: &str| raw.parse::<Version>().unwrap();
        assert!(parse("1.2.0-rc.1") < parse("1.2.0"));
        assert!(parse("1.2.0-rc.1") < parse("1.2.0-rc.2"));
        assert!(parse("1.2.0-alpha") < parse("1.2.0-beta"));
        assert!(parse("1.2.0-1") < parse("1.2.0-alpha"));
    }

    #[test]
    fn rejects_invalid_versions() {
        for raw in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            "1.2.x",
            "1.2.3-",
            "1.2.3-a..b",
        ] {
            assert!(raw.parse::<Version>().is_err(), "debió fallar: {raw}");
        }
    }
}
