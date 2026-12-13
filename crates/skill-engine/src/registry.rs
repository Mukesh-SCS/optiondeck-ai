//! Load and validate versioned OptionDesk skill definitions from `skills/*/SKILL.md`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("skills directory missing: {0}")]
    MissingDir(String),
    #[error("invalid skill file {0}: {1}")]
    Invalid(String, String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SkillDefinition {
    pub name: String,
    pub version: String,
    pub description: String,
    pub required_inputs: Vec<String>,
    pub preconditions: Vec<String>,
    pub permitted_tools: Vec<String>,
    pub dependencies: Vec<String>,
    pub failure_conditions: Vec<String>,
    pub output_schema: String,
    /// Markdown body after frontmatter (Ollama guidance only).
    pub body: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct SkillRegistry {
    skills: HashMap<String, SkillDefinition>,
}

impl SkillRegistry {
    pub fn load_from_dir(root: impl AsRef<Path>) -> Result<Self, RegistryError> {
        let root = root.as_ref();
        if !root.is_dir() {
            return Err(RegistryError::MissingDir(root.display().to_string()));
        }
        let mut skills = HashMap::new();
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let skill_path = entry.path().join("SKILL.md");
            if !skill_path.is_file() {
                continue;
            }
            let def = parse_skill_md(&skill_path)?;
            validate_skill(&def)?;
            if skills.contains_key(&def.name) {
                return Err(RegistryError::Invalid(
                    def.name.clone(),
                    "duplicate skill name".into(),
                ));
            }
            skills.insert(def.name.clone(), def);
        }
        let reg = Self { skills };
        reg.validate_dependencies()?;
        reg.validate_no_cycles()?;
        Ok(reg)
    }

    /// Production load: full directory plus required core skills present.
    pub fn load_production(root: impl AsRef<Path>) -> Result<Self, RegistryError> {
        let reg = Self::load_from_dir(root)?;
        reg.require_core_skills()?;
        Ok(reg)
    }

    pub fn content_hash(&self, name: &str) -> Option<String> {
        use sha2::{Digest, Sha256};
        let s = self.get(name)?;
        let raw = format!("{}|{}|{}|{}", s.name, s.version, s.description, s.body);
        Some(hex::encode(Sha256::digest(raw.as_bytes())))
    }

    fn require_core_skills(&self) -> Result<(), RegistryError> {
        for req in [
            "market-context",
            "trader-scanner",
            "trader-entry",
            "trader-exit",
            "trader-risk",
            "supervisor",
        ] {
            if !self.skills.contains_key(req) {
                return Err(RegistryError::Invalid(
                    req.into(),
                    "required skill missing at startup".into(),
                ));
            }
        }
        Ok(())
    }

    fn validate_no_cycles(&self) -> Result<(), RegistryError> {
        fn dfs(
            name: &str,
            skills: &HashMap<String, SkillDefinition>,
            path: &mut std::collections::HashSet<String>,
            done: &mut std::collections::HashSet<String>,
        ) -> Result<(), RegistryError> {
            if done.contains(name) {
                return Ok(());
            }
            if !path.insert(name.to_string()) {
                return Err(RegistryError::Invalid(
                    name.into(),
                    format!("dependency cycle involving '{name}'"),
                ));
            }
            if let Some(sk) = skills.get(name) {
                for dep in &sk.dependencies {
                    dfs(dep, skills, path, done)?;
                }
            }
            path.remove(name);
            done.insert(name.to_string());
            Ok(())
        }
        let mut done = std::collections::HashSet::new();
        for start in self.skills.keys() {
            let mut path = std::collections::HashSet::new();
            dfs(start, &self.skills, &mut path, &mut done)?;
        }
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&SkillDefinition> {
        self.skills.get(name)
    }

    pub fn list(&self) -> Vec<&SkillDefinition> {
        let mut v: Vec<_> = self.skills.values().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    pub fn len(&self) -> usize {
        self.skills.len()
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty()
    }

    pub fn ollama_instructions(&self, name: &str) -> Option<String> {
        self.get(name).map(|s| {
            format!(
                "Skill: {} v{}\n{}\n\n{}",
                s.name, s.version, s.description, s.body
            )
        })
    }

    fn validate_dependencies(&self) -> Result<(), RegistryError> {
        for skill in self.skills.values() {
            for dep in &skill.dependencies {
                if !self.skills.contains_key(dep) {
                    return Err(RegistryError::Invalid(
                        skill.name.clone(),
                        format!("missing dependency skill '{dep}'"),
                    ));
                }
            }
            const ALLOWLIST: &[&str] = &[
                "market_snapshot",
                "scan_market",
                "evaluate_opening_range",
                "list_strategies",
                "stable_signal_id",
                "evaluate_entry",
                "build_underlying_plan",
                "evaluate_live_eligibility",
                "classify_regime",
                "analyze_multi_timeframe",
                "signal_store",
                "decision_engine",
                "budget_snapshot",
                "alert_envelope",
                "fetch_news_rss",
                "list_news",
                "economic_calendar",
                "load_skill_manifest",
                "run_skill_pipeline",
                "evaluate_decision",
                "cache_analysis_bundle",
            ];
            for tool in &skill.permitted_tools {
                let t = tool.to_ascii_lowercase();
                if t.contains("shell")
                    || t.contains("broker")
                    || t.contains("order")
                    || t.contains("credential")
                {
                    return Err(RegistryError::Invalid(
                        skill.name.clone(),
                        format!("forbidden permitted_tool '{tool}'"),
                    ));
                }
                if !ALLOWLIST.contains(&tool.as_str()) && !tool.is_empty() {
                    // Soft warn via invalid if clearly unsafe; otherwise allow research-named tools
                    if t.contains("exec") || t.contains("bash") || t.contains("cmd") {
                        return Err(RegistryError::Invalid(
                            skill.name.clone(),
                            format!("tool '{tool}' not on permit allowlist"),
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

fn validate_skill(def: &SkillDefinition) -> Result<(), RegistryError> {
    if def.name.is_empty() || def.version.is_empty() || def.description.is_empty() {
        return Err(RegistryError::Invalid(
            def.path.display().to_string(),
            "name, version, description required".into(),
        ));
    }
    if def.output_schema.is_empty() {
        return Err(RegistryError::Invalid(
            def.name.clone(),
            "output_schema required".into(),
        ));
    }
    Ok(())
}

fn parse_skill_md(path: &Path) -> Result<SkillDefinition, RegistryError> {
    let text = fs::read_to_string(path)?;
    let (fm, body) = split_frontmatter(&text).ok_or_else(|| {
        RegistryError::Invalid(
            path.display().to_string(),
            "missing YAML frontmatter".into(),
        )
    })?;
    let mut name = String::new();
    let mut version = String::new();
    let mut description = String::new();
    let mut required_inputs = Vec::new();
    let mut preconditions = Vec::new();
    let mut permitted_tools = Vec::new();
    let mut dependencies = Vec::new();
    let mut failure_conditions = Vec::new();
    let mut output_schema = String::new();

    for line in fm.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim();
            let v = v.trim().trim_matches('"').trim_matches('\'');
            match k {
                "name" => name = v.to_string(),
                "version" => version = v.to_string(),
                "description" => description = v.to_string(),
                "output_schema" => output_schema = v.to_string(),
                "required_inputs" => required_inputs = parse_list(v),
                "preconditions" => preconditions = parse_list(v),
                "permitted_tools" => permitted_tools = parse_list(v),
                "dependencies" => dependencies = parse_list(v),
                "failure_conditions" => failure_conditions = parse_list(v),
                _ => {}
            }
        }
    }

    // Multi-line description via folded YAML is rare; keep first line only.
    Ok(SkillDefinition {
        name,
        version,
        description,
        required_inputs,
        preconditions,
        permitted_tools,
        dependencies,
        failure_conditions,
        output_schema,
        body: body.trim().to_string(),
        path: path.to_path_buf(),
    })
}

fn split_frontmatter(text: &str) -> Option<(String, String)> {
    let trimmed = text.trim_start();
    if !trimmed.starts_with("---") {
        return None;
    }
    let rest = &trimmed[3..];
    let end = rest.find("\n---")?;
    let fm = rest[..end].trim().to_string();
    let body = rest[end + 4..].to_string();
    Some((fm, body))
}

fn parse_list(v: &str) -> Vec<String> {
    let v = v.trim();
    if v.starts_with('[') && v.ends_with(']') {
        v[1..v.len() - 1]
            .split(',')
            .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
            .filter(|s| !s.is_empty())
            .collect()
    } else if v.is_empty() {
        vec![]
    } else {
        vec![v.to_string()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn validates_skill_definition() {
        let dir = tempfile::tempdir().unwrap();
        let skill_dir = dir.path().join("trader-scanner");
        fs::create_dir_all(&skill_dir).unwrap();
        let mut f = fs::File::create(skill_dir.join("SKILL.md")).unwrap();
        write!(
            f,
            r#"---
name: trader-scanner
version: "1.0.0"
description: Scan setups
required_inputs: [candles]
preconditions: [session_open]
permitted_tools: [market_snapshot]
dependencies: []
failure_conditions: [insufficient_data]
output_schema: ScanResult
---
# Scanner
Explain only.
"#
        )
        .unwrap();
        let reg = SkillRegistry::load_from_dir(dir.path()).unwrap();
        assert_eq!(reg.len(), 1);
        assert_eq!(reg.get("trader-scanner").unwrap().version, "1.0.0");
    }

    #[test]
    fn rejects_forbidden_tools() {
        let dir = tempfile::tempdir().unwrap();
        let skill_dir = dir.path().join("bad");
        fs::create_dir_all(&skill_dir).unwrap();
        let mut f = fs::File::create(skill_dir.join("SKILL.md")).unwrap();
        write!(
            f,
            r#"---
name: bad
version: "1.0.0"
description: bad
required_inputs: []
preconditions: []
permitted_tools: [shell_exec]
dependencies: []
failure_conditions: []
output_schema: X
---
"#
        )
        .unwrap();
        assert!(SkillRegistry::load_from_dir(dir.path()).is_err());
    }
}
