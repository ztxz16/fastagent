//! A conversation owns a project ID. Only the trusted host registry maps it
//! to a directory. Never change the server's process-wide working directory.
use anyhow::{Context, Result, ensure};
use fastagent::store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::ErrorKind,
    os::unix::fs::DirBuilderExt,
    path::{Component, Path, PathBuf},
};

pub fn legacy() -> String {
    "work".into()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
}

pub struct Projects {
    home: PathBuf,
    roots: Vec<PathBuf>,
    pub entries: Vec<Project>,
}

fn read<T: serde::de::DeserializeOwned + Default>(file: &str) -> Result<T> {
    match fs::read(file) {
        Ok(bytes) => {
            Ok(serde_json::from_slice(&bytes).with_context(|| format!("无法读取 {file}"))?)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.into()),
    }
}

impl Projects {
    pub fn load() -> Result<Self> {
        let home = std::env::current_dir()?;
        let work = home.join("work");
        let mut roots = vec![home.join("projects"), work.clone()];
        let extra: Vec<PathBuf> = if std::env::var_os("FASTAGENT_HUB_ENDPOINT").is_some() {
            std::env::var_os("FASTAGENT_HUB_PROJECTS")
                .map(PathBuf::from)
                .into_iter()
                .collect()
        } else {
            read("settings/project-roots.json")?
        };
        for base in extra {
            ensure!(
                base.is_absolute() && base.parent().is_some(),
                "项目根目录配置不正确"
            );
            if !roots.contains(&base) {
                roots.push(base)
            }
        }
        let mut entries = vec![Project {
            id: legacy(),
            name: "work".into(),
            path: work,
        }];
        let saved: Vec<Project> = read("settings/projects.json")?;
        entries.extend(saved);
        Ok(Self {
            home,
            roots,
            entries,
        })
    }
    pub fn find(&self, id: &str) -> Result<&Project> {
        self.entries
            .iter()
            .find(|p| p.id == id)
            .context("找不到该项目，请刷新列表")
    }
    fn permitted(&self, path: &Path) -> bool {
        if path.starts_with(&self.home) && !self.roots[..2].iter().any(|r| path.starts_with(r)) {
            return false;
        }
        self.roots.iter().any(|root|path.strip_prefix(root).is_ok_and(|rest|
            rest.components().all(|part| matches!(part,Component::Normal(s) if s.to_str().is_some_and(|v|!v.starts_with('.')&&!v.contains(char::is_control)))))
        )
    }
    fn resolve(&self, input: &str) -> Result<PathBuf> {
        ensure!(
            !input.is_empty() && input.len() <= 4096 && !input.contains(['\\', '\0']),
            "请输入开发机上的 Linux 文件夹路径"
        );
        let path = self.roots[0].join(input);
        ensure!(self.permitted(&path), "请从可用目录中选择项目文件夹");
        Ok(path)
    }
    fn check_dir(&self, path: &Path) -> Result<()> {
        ensure!(self.permitted(path), "项目目录不在可用范围");
        let real = path.canonicalize().context("文件夹不存在或无法访问")?;
        ensure!(
            real == path && real.is_dir(),
            "请指定实际文件夹，不能使用符号链接"
        );
        Ok(())
    }
    pub fn directory(&self, id: &str) -> Result<&Path> {
        let path = &self.find(id)?.path;
        self.check_dir(path)?;
        Ok(path)
    }
    fn selectable(&self, path: &Path) -> bool {
        path == self.roots[1]
            || (!self.roots.contains(&path.to_owned()) && !self.home.starts_with(path))
    }
    pub fn browse(&self, input: &str) -> Result<Value> {
        let path = if input.is_empty() {
            self.roots[0].clone()
        } else {
            self.resolve(input)?
        };
        self.check_dir(&path)?;
        let mut folders = vec![];
        for entry in fs::read_dir(&path)? {
            let Ok(f) = entry else { continue };
            if !f.file_type().is_ok_and(|ty| ty.is_dir()) || !self.permitted(&f.path()) {
                continue;
            }
            if let Ok(name) = f.file_name().into_string() {
                folders.push(name)
            }
        }
        folders.sort();
        let parent = path.parent().filter(|p| self.permitted(p));
        Ok(
            json!({"path":path,"parent":parent,"roots":self.roots,"folders":folders,"selectable":self.selectable(&path)}),
        )
    }
    pub fn register(&mut self, input: &str, create: bool, project_id: String) -> Result<String> {
        let path = self.resolve(input)?;
        ensure!(self.selectable(&path), "请进入一个具体的项目文件夹");
        if create {
            self.check_dir(path.parent().context("请选择父目录")?)?;
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .context("无法新建文件夹，如已存在请选择「打开文件夹」")?;
        }
        self.check_dir(&path)?;
        if let Some(project) = self.entries.iter().find(|p| p.path == path) {
            return Ok(project.id.clone());
        }
        let name = path
            .file_name()
            .and_then(|v| v.to_str())
            .context("文件夹名称无效")?
            .to_owned();
        let project = Project {
            id: project_id.clone(),
            name,
            path,
        };
        let mut entries = self.entries[1..].to_vec();
        entries.push(project.clone());
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create("settings")?;
        store::atomic(
            Path::new("settings"),
            "projects.json",
            &serde_json::to_vec(&entries)?,
        )?;
        self.entries.push(project);
        Ok(project_id)
    }
}
