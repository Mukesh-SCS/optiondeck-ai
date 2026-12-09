use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Supported chart intervals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Timeframe {
    M1,
    M5,
    M15,
    M30,
    H1,
    D1,
}

impl Timeframe {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::M1 => "1m",
            Self::M5 => "5m",
            Self::M15 => "15m",
            Self::M30 => "30m",
            Self::H1 => "1h",
            Self::D1 => "1d",
        }
    }

    pub fn yahoo_interval(self) -> &'static str {
        self.as_str()
    }

    /// Default Yahoo `range` query for a useful history window.
    pub fn default_yahoo_range(self) -> &'static str {
        match self {
            Self::M1 => "1d",
            Self::M5 => "5d",
            Self::M15 => "5d",
            Self::M30 => "1mo",
            Self::H1 => "1mo",
            Self::D1 => "1y",
        }
    }

    pub fn duration_secs(self) -> i64 {
        match self {
            Self::M1 => 60,
            Self::M5 => 300,
            Self::M15 => 900,
            Self::M30 => 1_800,
            Self::H1 => 3_600,
            Self::D1 => 86_400,
        }
    }

    pub fn all() -> &'static [Timeframe] {
        &[
            Self::M1,
            Self::M5,
            Self::M15,
            Self::M30,
            Self::H1,
            Self::D1,
        ]
    }
}

impl fmt::Display for Timeframe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Timeframe {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "1m" | "1min" | "m1" => Ok(Self::M1),
            "5m" | "5min" | "m5" => Ok(Self::M5),
            "15m" | "15min" | "m15" => Ok(Self::M15),
            "30m" | "30min" | "m30" => Ok(Self::M30),
            "1h" | "60m" | "h1" => Ok(Self::H1),
            "1d" | "d1" | "day" | "daily" => Ok(Self::D1),
            other => Err(format!("unsupported timeframe: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_aliases() {
        assert_eq!("5m".parse::<Timeframe>().unwrap(), Timeframe::M5);
        assert_eq!("1h".parse::<Timeframe>().unwrap(), Timeframe::H1);
        assert!("2m".parse::<Timeframe>().is_err());
    }
}
