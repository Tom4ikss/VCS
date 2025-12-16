use std::collections::{HashMap, HashSet};
use std::path::{PathBuf, Path};
use std::fs;
use std::io;
use std::rc::Rc;
use ptree::{TreeBuilder, print_tree};
use serde::{Serialize, Deserialize};
use log::{warn};
use crate::branch::Branch;
use crate::commit::{Commit, FileBlob};

#[derive(Debug)]
#[allow(dead_code)]
pub enum VcsError {
    BranchNotFound(String),
    CommitNotFound(String),
    NoInitialCommit,
    IoError(String),
    SerializeError(String),
    MergeError(String),
    Unknown(String),
}

type VcsResult<T> = Result<T, VcsError>;

type ChildrenMap = HashMap<String, Vec<String>>;

#[derive(Debug, Serialize, Deserialize)]
pub struct Repository {
    pub root: PathBuf,
    pub head: String,
    pub branches: HashMap<String, Branch>,
    pub commits: HashMap<String, Commit>,
    pub initial_commit: Option<String>,
}


impl Repository {
    pub fn init(path: PathBuf) -> VcsResult<Self> {

        if !path.exists() {
            fs::create_dir(&path)
                .map_err(|e| VcsError::IoError(format!("Failed to create directory: {}", e)))?;
        }

        let vcs_dir = path.join(".vcs");
        if !vcs_dir.exists() {
            fs::create_dir(&vcs_dir)
                .map_err(|e| VcsError::IoError(format!("Failed to create directory: {}", e)))?;
        }


        let mut branches = HashMap::new();
        branches.insert("main".to_string(), Branch::new("main"));

        let repo = Self {
            branches,
            head: "main".to_string(),
            commits: HashMap::new(),
            root: path,
            initial_commit: None,
        };

        repo.save()?;

        Ok(repo)
    }

    pub fn save(&self) -> VcsResult<()> {
        let vcs_dir = self.root.join(".vcs");
        let repo_file = vcs_dir.join("repo.json");


        let json = serde_json::to_string_pretty(self).
            map_err(|e| VcsError::MergeError(e.to_string()))?;

        fs::write(repo_file, json)
            .map_err(|e| VcsError::IoError(e.to_string()))?;

        Ok(())
    }

    pub fn load(root: PathBuf) -> VcsResult<Repository> {
        let repo_file = root.join(".vcs").join("repo.json");

        let data = fs::read_to_string(repo_file)
            .map_err(|e| VcsError::IoError(e.to_string()))?;

        let repo = serde_json::from_str::<Repository>(&data)
            .map_err(|e| VcsError::SerializeError(e.to_string()))?;

        Ok(repo)
    }

    pub(crate) fn build_children_map(&self) -> VcsResult<ChildrenMap> {

        let mut children: ChildrenMap = HashMap::new();

        for commit in self.commits.values() {
            if let Some(parent) = &commit.parent {
                children
                    .entry(parent.clone())
                    .or_default()
                    .push(commit.id.clone());
            }
        }

        Ok(children)
    }

    fn build_tree(
        &self,
        commit_id: &str,
        children: &ChildrenMap,
        visited: &mut HashSet<String>,
        builder: &mut TreeBuilder,
    ) {

        visited.insert(commit_id.to_string());

        let commit = self.commits.get(commit_id).expect("Commit must exists");

        let label = if commit.merge_parent.is_some() {
            format!("{} (merged with source {})", commit.id, commit.merge_parent.clone().unwrap())
        } else {
            commit.id.clone()
        };

        builder.begin_child(label);

        if let Some(kids) = children.get(commit_id) {
            for child_id in kids {
                self.build_tree(child_id, children, visited, builder);
            }
        }

        builder.end_child();
    }


    pub fn log_as_tree(&self) -> VcsResult<()> {

        let root = self.initial_commit
            .as_ref()
            .ok_or(VcsError::NoInitialCommit)?;

        let children = self.build_children_map()?;
        let mut visited = HashSet::new();

        let mut builder = TreeBuilder::new(root.clone());

        if let Some(root_children) = children.get(root) {
            for child in root_children {
                self.build_tree(child, &children, &mut visited, &mut builder);
            }
        }

        let tree = builder.build();
        print_tree(&tree)
            .map_err(|e| VcsError::Unknown(e.to_string()))?;

        Ok(())
    }

    pub fn load_or_init(root: PathBuf) -> VcsResult<Repository> {
        let vcs_dir = root.join(".vcs");

        if vcs_dir.exists() {
            Self::load(root)
        } else {
            Self::init(root)
        }
    }

    fn collect_files_recursively(
        &self,
        current_path: &Path,
        root_path: &Path,
        files: &mut HashMap<String, String>
    ) -> io::Result<()> {
        for entry in fs::read_dir(current_path)? {
            let entry = entry?;
            let path = entry.path();

            if path.file_name().map(|n| n == ".vcs").unwrap_or(false) {
                continue;
            }

            if path.is_dir() {
                self.collect_files_recursively(&path, root_path, files)?;
            } else if path.is_file() {
                let content = fs::read_to_string(&path)?;

                let relative_path = path
                    .strip_prefix(root_path)
                    .unwrap()
                    .to_string_lossy()
                    .to_string();

                files.insert(relative_path, content);
            }
        }
        Ok(())
    }

    pub fn collect_files(&self) -> VcsResult<HashMap<String, String>> {
        let mut files = HashMap::new();
        self.collect_files_recursively(&self.root, &self.root, &mut files)
            .map_err(|e| VcsError::MergeError(e.to_string()))?;
        Ok(files)
    }

    fn current_branch_mut(&mut self) -> VcsResult<&mut Branch> {
        self.branches
            .get_mut(&self.head)
            .ok_or(VcsError::BranchNotFound(self.head.clone()))
    }

    pub fn commit(&mut self, message: &str) -> VcsResult<String> {

        let branch = self.branches.get(&self.head)
            .ok_or(VcsError::CommitNotFound(self.head.clone()))?;

        let parent = branch.head.clone();


        let raw_files = self.collect_files()?;

        let mut files = HashMap::new();

        for (path, content) in raw_files {
            files.insert(
                path,
                Rc::new( FileBlob { content }),
            );
        }

        let id = format!("{}-c{}", branch.name, self.commits.len() + 1);

        if parent.is_none() {
            if self.initial_commit.is_none() {
                self.initial_commit = Some(id.clone());
            } else {
                return Err(VcsError::Unknown("Must be unreachable".to_string()));
            }
        }

        let commit = Commit::new(id.clone(), message.to_string(), parent, None, files);


        self.commits.insert(id.clone(), commit);

        self.current_branch_mut()?.head = Some(id.clone());


        Ok(id)
    }

    pub fn branch(&mut self, name: &str) -> VcsResult<()> {

        if self.initial_commit.is_none() {
            return Err(VcsError::NoInitialCommit);
        }

        let head = self.current_branch_mut()?.head.clone();
        let mut new_branch = Branch::new(name);
        new_branch.head = head;
        self.branches.insert(name.to_string(), new_branch);
        Ok(())
    }

    pub fn current(&self) -> VcsResult<String> {
        Ok(self.head.clone())
    }

    fn clear_working_dir(&self) -> VcsResult<()> {
        for entry in fs::read_dir(&self.root)
            .map_err(|e| VcsError::IoError(e.to_string()))? {
            let entry = entry.map_err(|e| VcsError::IoError(e.to_string()))?;
            let path = entry.path();

            if path.file_name().map(|n| n == ".vcs").unwrap_or(false) {
                continue;
            }

            if path.is_dir() {
                fs::remove_dir_all(path).map_err(|e| VcsError::IoError(e.to_string()))?;
            } else {
                fs::remove_file(path).map_err(|e| VcsError::IoError(e.to_string()))?;
            }
        }
        Ok(())
    }

    pub fn checkout(&mut self, branch_name: &str) -> VcsResult<()> {

        if self.initial_commit.is_none() {
            return Err(VcsError::NoInitialCommit);
        }

        let branch = self.branches.get(branch_name)
            .ok_or(VcsError::BranchNotFound(branch_name.to_string()))?;

        self.clear_working_dir()?;

        if let Some(commit_id) = &branch.head {
            let commit = self.commits
                .get(commit_id)
                .ok_or(VcsError::CommitNotFound(commit_id.clone()))?;

            for (relative_path, blob) in &commit.files {
                let full_path = self.root.join(relative_path);

                if let Some(parent) = full_path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|err| VcsError::IoError(err.to_string()))?;
                }

                fs::write(&full_path, &blob.content)
                    .map_err(|err| VcsError::IoError(err.to_string()))?
            }
        }

        self.head = branch_name.to_string();
        Ok(())
    }

    fn find_common_ancestor(
        commits: &HashMap<String, Commit>,
        a: &String,
        b: &String,
    ) -> VcsResult<String> {
        let mut visited = HashSet::new();
        let mut current = Some(a.clone());

        while let Some(id) = current {
            visited.insert(id.clone());
            current = commits.get(&id)
                .ok_or(VcsError::CommitNotFound(id))?.parent.clone();
        }

        let mut current = Some(b.clone());
        while let Some(id) = current {
            if visited.contains(&id) {
                return Ok(id);
            }
            current = commits.get(&id)
                .ok_or(VcsError::CommitNotFound(id))?.parent.clone();
        }

        Err(VcsError::CommitNotFound(a.clone()))
    }

    fn merge_files(
        ancestor: &Commit,
        target: &Commit,
        source: &Commit,
    ) -> VcsResult<HashMap<String, Rc<FileBlob>>> {

        let mut merged = HashMap::new();

        let keys = ancestor
            .files
            .keys()
            .chain(target.files.keys())
            .chain(source.files.keys())
            .collect::<HashSet<_>>();

        for key in keys {
            let a = ancestor.files.get(key);
            let t = target.files.get(key);
            let s = source.files.get(key);

            match (a, t, s) {
                (_, Some(t), None) => {
                    merged.insert(key.clone(), t.clone());
                }
                (_, None, Some(s)) => {
                    merged.insert(key.clone(), s.clone());
                }
                (Some(a), Some(t), Some(s)) => {
                    if t.content == s.content {
                        merged.insert(key.clone(), t.clone());
                    } else if a.content == t.content {
                        merged.insert(key.clone(), s.clone());
                    } else if a.content == s.content {
                        merged.insert(key.clone(), t.clone());
                    } else {
                        warn!("[MERGE WARN]: File {} exists in both branches, target branch file will be replaced by source branch file", key.clone());
                        merged.insert(key.clone(), s.clone());
                    }
                }
                (None, Some(t), Some(s)) => {
                    if t.content != s.content {
                        warn!("[MERGE WARN]: File {} exists in both branches, target branch file will be replaced by source branch file", key.clone());
                    }
                    merged.insert(key.clone(), s.clone());
                }

                _ => {}
            }
        }


        Ok(merged)

    }

    pub fn merge(&mut self, source_branch: &str,) -> VcsResult<()> {

        if self.initial_commit.is_none() {
            return Err(VcsError::NoInitialCommit);
        }

        let target_branch = self.head.clone();

        if target_branch == source_branch {
            return Err(VcsError::MergeError("Can not merge branch with itself".to_string()));
        }

        let target_head = self.branches[&target_branch].head.clone()
            .ok_or(VcsError::BranchNotFound(target_branch.clone()))?;

        let source_head = self.branches[source_branch].head.clone()
            .ok_or(VcsError::BranchNotFound(source_branch.to_string()))?;

        let ancestor_id = Self::find_common_ancestor(
            &self.commits,
            &target_head,
            &source_head
        )?;

        // fast-forward
        if ancestor_id == target_head {

            let source_head_commit = self.commits.get(source_head.as_str())
                .ok_or(VcsError::CommitNotFound(source_head.clone()))?;

            let id = format!("merge-c{}", self.commits.len() + 1);

            let merge_commit = Commit::clone_with(
                source_head_commit,
                id.clone(),
                format!("merge {}", source_branch),
                Some(target_head.clone()),
                Some(source_head.clone()),
            );

            self.commits.insert(id.clone(), merge_commit);
            self.current_branch_mut()?.head = Some(id.clone());

            self.checkout(&target_branch)?;
            return Ok(());
        }

        let ancestor = self.commits.get(&ancestor_id).ok_or(VcsError::CommitNotFound(ancestor_id.clone()))?;
        let target = self.commits.get(&target_head).ok_or(VcsError::CommitNotFound(target_head.clone()))?;
        let source = self.commits.get(&source_head).ok_or(VcsError::CommitNotFound(source_head.clone()))?;

        let files = Self::merge_files(ancestor, target, source)?;

        let id = format!("merge-c{}", self.commits.len() + 1);

        let commit = Commit::new(
            id.clone(),
            format!("merge {}", source_branch),
            Some(target_head.clone()),
            Some(source_head.clone()),
            files,
        );

        self.commits.insert(id.clone(), commit);
        self.current_branch_mut()?.head = Some(id.clone());


        self.checkout(&target_branch)?; // !!!IMPORTANT!!! to load new commit in fs

        Ok(())
    }



}