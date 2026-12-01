use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Take {
    pub path: String,
    pub duration_seconds: f32,
    pub stale: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Block {
    pub id: u64,
    pub text: String,
    pub narration: bool,
    #[serde(default)]
    pub takes: Vec<Take>,
    #[serde(default)]
    pub selected_take: Option<usize>,
    #[serde(default)]
    pub text_snapshot: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(skip)]
    pub root: Option<PathBuf>,
}
impl Default for Project {
    fn default() -> Self {
        Self {
            name: "Projeto sem título".into(),
            blocks: vec![],
            root: None,
        }
    }
}
impl Project {
    pub fn from_script(name: impl Into<String>, script: &str) -> Self {
        let blocks = split_script(script)
            .into_iter()
            .enumerate()
            .map(|(i, text)| {
                let trimmed = text.trim();
                let guidance = (trimmed.starts_with('#')
                    && trimmed.chars().take_while(|c| *c == '#').count() <= 6)
                    || (trimmed.starts_with('[') && trimmed.ends_with(']'));
                Block {
                    id: i as u64 + 1,
                    text,
                    narration: !guidance,
                    takes: vec![],
                    selected_take: None,
                    text_snapshot: None,
                }
            })
            .collect();
        Self {
            name: name.into(),
            blocks,
            root: None,
        }
    }
    pub fn save(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir).context("Não foi possível criar a pasta do projeto")?;
        let json = serde_json::to_vec_pretty(self)?;
        let tmp = dir.join("project.json.tmp");
        fs::write(&tmp, json)?;
        let dest = dir.join("project.json");
        let backup = dir.join("project.json.bak");
        if backup.exists() {
            fs::remove_file(&backup)?;
        }
        if dest.exists() {
            fs::rename(&dest, &backup)?;
        }
        if let Err(error) = fs::rename(&tmp, &dest) {
            if backup.exists() {
                let _ = fs::rename(&backup, &dest);
            }
            return Err(error).context("Não foi possível finalizar o salvamento do projeto");
        }
        if backup.exists() {
            fs::remove_file(backup)?;
        }
        fs::write(
            dir.join("roteiro.txt"),
            self.blocks
                .iter()
                .map(|b| b.text.clone())
                .collect::<Vec<_>>()
                .join("\n\n"),
        )?;
        Ok(())
    }
    pub fn load(dir: &Path) -> Result<Self> {
        let p = dir.join("project.json");
        let mut v: Self = serde_json::from_slice(
            &fs::read(&p).context("Projeto incompleto: project.json ausente")?,
        )?;
        v.root = Some(dir.to_path_buf());
        Ok(v)
    }
    pub fn selected_take_path(&self, b: &Block) -> Option<PathBuf> {
        let i = b.selected_take?;
        let t = b.takes.get(i)?;
        let root = self.root.as_ref()?;
        safe_join(root, &t.path).ok()
    }
    pub fn mark_stale(block: &mut Block) {
        if block
            .text_snapshot
            .as_deref()
            .is_some_and(|s| s != block.text)
        {
            for t in &mut block.takes {
                t.stale = true
            }
        }
    }
}
pub fn split_script(script: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = Vec::new();
    for line in script.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                result.push(current.join("\n"));
                current.clear();
            }
        } else {
            current.push(line.trim_end());
        }
    }
    if !current.is_empty() {
        result.push(current.join("\n"));
    }
    result
}
pub fn safe_join(root: &Path, relative: &str) -> Result<PathBuf> {
    let rel = Path::new(relative);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        anyhow::bail!("Caminho de áudio inválido")
    }
    Ok(root.join(rel))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_paragraphs_and_normalizes_crlf() {
        assert_eq!(split_script("Um\r\n\r\nDois"), vec!["Um", "Dois"])
    }
    #[test]
    fn markdown_title_and_bracket_are_guidance() {
        let p = Project::from_script("x", "# Título\n\n[ENTRA TRILHA]\n\nTexto");
        assert_eq!(p.blocks.len(), 3);
        assert!(!p.blocks[0].narration);
        assert!(!p.blocks[1].narration);
        assert!(p.blocks[2].narration)
    }
    #[test]
    fn selected_take_and_stale_detection() {
        let mut b = Block {
            id: 1,
            text: "A".into(),
            narration: true,
            takes: vec![Take {
                path: "audio/a.wav".into(),
                duration_seconds: 1.,
                stale: false,
            }],
            selected_take: Some(0),
            text_snapshot: Some("A".into()),
        };
        assert_eq!(
            b.takes.get(b.selected_take.unwrap()).unwrap().path,
            "audio/a.wav"
        );
        b.text = "B".into();
        Project::mark_stale(&mut b);
        assert!(b.takes[0].stale)
    }
    #[test]
    fn rejects_parent_paths() {
        assert!(safe_join(Path::new("."), "../secrets.wav").is_err());
        assert!(safe_join(Path::new("."), "audio/take.wav").is_ok())
    }
    #[test]
    fn saves_and_loads_project() {
        let dir = std::env::temp_dir().join(format!("narrarust-test-{}", std::process::id()));
        let p = Project::from_script("Teste", "Olá");
        p.save(&dir).unwrap();
        let loaded = Project::load(&dir).unwrap();
        assert_eq!(loaded.blocks.len(), 1);
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn reports_incomplete_project() {
        let dir = std::env::temp_dir().join(format!("narrarust-empty-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(Project::load(&dir).is_err());
        let _ = fs::remove_dir_all(dir);
    }
}
