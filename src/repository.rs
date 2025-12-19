use std::collections::{HashMap, HashSet};
use std::path::{PathBuf, Path};
use std::fs;
use ptree::{TreeBuilder, print_tree};
use serde::{Serialize, Deserialize};
use log::{warn};
use crate::branch::{Branch};
use crate::commit::{Commit, FileBlob};
use crate::utils::{NormalizedPath};
use crate::errors::{VcsError, VcsResult};
use crate::store::BlobStore;

type ChildrenMap = HashMap<String, Vec<String>>;


#[derive(Debug, Serialize, Deserialize)]
pub struct RepoStatus {
    pub modified: Vec<NormalizedPath>,
    pub added: Vec<NormalizedPath>,
    pub deleted: Vec<NormalizedPath>,
}

impl RepoStatus {
    pub fn default() -> RepoStatus {
        Self {
            added: vec![],
            deleted: vec![],
            modified: vec![],
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Repository {
    pub root: PathBuf,
    pub head: String,
    pub branches: HashMap<String, Branch>,
    pub commits: HashMap<String, Commit>,
    pub initial_commit: Option<String>,
    pub store: BlobStore,
}


impl Repository {
    pub fn init(path: PathBuf) -> VcsResult<Self> {

        if !path.exists() {
            fs::create_dir(&path)?;
        }

        let vcs_dir = path.join(".vcs");
        if !vcs_dir.exists() {
            fs::create_dir(&vcs_dir)?;
        }

        let repo_file_path = vcs_dir.join("repo.json");
        if !repo_file_path.exists() {
            fs::File::create(&repo_file_path)?;
        }


        let mut branches = HashMap::new();
        branches.insert("main".to_string(), Branch::new("main"));

        let repo = Self {
            branches,
            head: "main".to_string(),
            commits: HashMap::new(),
            root: path,
            initial_commit: None,
            store: BlobStore::new(vcs_dir)?,
        };

        repo.save()?;

        Ok(repo)
    }

    pub fn load_or_init(root: PathBuf) -> VcsResult<Self> {
        let vcs_dir = root.join(".vcs");

        if vcs_dir.exists() {
            Self::load(root)
        } else {
            Self::init(root)
        }
    }

    pub fn save(&self) -> VcsResult<()> {
        let vcs_dir = self.root.join(".vcs");
        let repo_file = vcs_dir.join("repo.json");


        let json = serde_json::to_string_pretty(self)?;

        fs::write(repo_file, json)?;

        Ok(())
    }

    pub fn load(root: PathBuf) -> VcsResult<Self> {
        let repo_file = root.join(".vcs").join("repo.json");

        let data = fs::read_to_string(repo_file)?;

        let repo = serde_json::from_str::<Self>(&data)?;

        Ok(repo)
    }
}


impl Repository {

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

    pub fn commit(&mut self, message: &str) -> VcsResult<String> {

        let branch = self.get_branch(&self.head)?;

        let parent_id = branch.head.clone();

        let mut raw_files = self.scan_dir()?;


        let mut files = HashMap::new();

        if let Some(parent_id) = &parent_id {
            let parent_files = &self.get_commit(parent_id)?.files;

            for path in parent_files.keys() {
                match raw_files.remove(path) {
                    Some(metadata) => {
                        let parent_file_blob = parent_files.get(path).unwrap();
                        if metadata.len() != parent_file_blob.size || metadata.modified()? != parent_file_blob.timestamp {
                            files.insert(
                                path.clone(),
                                FileBlob {
                                    hash: self.store.save_blob(&fs::read(path.clone().into_inner())?)?,
                                    size: metadata.len(),
                                    timestamp: metadata.modified()?,
                                }
                            );
                            println!("MODIFIED: {}", path);
                        } else {
                            files.insert(
                                path.clone(),
                                parent_file_blob.clone(),
                            );
                        }
                    }
                    None => {
                        println!("DELETED: {}", path);
                    }
                }
            }
        }


        for (path, metadata) in raw_files {

            let bytes = fs::read(path.clone().into_inner())?;

            files.insert(
                path.clone(),
                FileBlob {
                    hash: self.store.save_blob(&bytes)?,
                    size: metadata.len(),
                    timestamp: metadata.modified()?,
                },
            );

            println!("ADDED: {}", path);
        }

        let id = format!("{}-c{}", branch.name, self.commits.len() + 1);

        if parent_id.is_none() {
            if self.initial_commit.is_none() {
                self.initial_commit = Some(id.clone());
            } else {
                return Err(VcsError::Unknown("Unreachable code only initial commit has no parent".to_string()));
            }
        }

        let commit = Commit::new(id.clone(), message.to_string(), parent_id, None, files);


        self.commits.insert(id.clone(), commit);

        self.current_branch_mut()?.head = Some(id.clone());


        Ok(id)
    }

    pub fn current(&self) -> VcsResult<String> {
        Ok(self.head.clone())
    }

    fn get_normalized_path(&self, path: &PathBuf) -> VcsResult<NormalizedPath> {
        Ok(NormalizedPath::new(path.strip_prefix(&self.root)?))
    }

    fn get_commit(&self, commit_id: &String) -> VcsResult<&Commit> {
        Ok(
            self.commits
                .get(commit_id)
                .ok_or(VcsError::CommitNotFound(commit_id.clone()))?
        )
    }

    fn get_branch(&self, branch_id: &String) -> VcsResult<&Branch> {
        Ok(
            self.branches
                .get(branch_id)
                .ok_or(VcsError::BranchNotFound(branch_id.clone()))?
        )
    }

    fn current_branch_mut(&mut self) -> VcsResult<&mut Branch> {
        self.branches
            .get_mut(&self.head)
            .ok_or(VcsError::BranchNotFound(self.head.clone()))
    }

    fn scan_dir(&self) -> VcsResult<HashMap<NormalizedPath, fs::Metadata>> {
        let mut files = HashMap::new();
        self.scan_dir_recursively(&self.root, &self.root, &mut files)?;
        Ok(files)
    }

    fn scan_dir_recursively(
        &self,
        current_path: &Path,
        root_path: &Path,
        files: &mut HashMap<NormalizedPath, fs::Metadata>,
    ) -> VcsResult<()> {
        for entry in fs::read_dir(current_path)? {
            let entry = entry?;
            let path = entry.path();

            if path.file_name().map(|n| n == ".vcs").unwrap_or(false) {
                continue;
            }

            if path.is_dir() {
                self.scan_dir_recursively(&path, root_path, files)?;
            } else if path.is_file() {
                let metadata = fs::metadata(&path)?;
                files.insert(self.get_normalized_path(&path)?, metadata);
            }
        }
        Ok(())
    }


}

impl Repository {
    fn clear_working_dir(&self) -> VcsResult<()> {
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let path = entry.path();

            if path.file_name().map(|n| n == ".vcs").unwrap_or(false) {
                continue;
            }

            if path.is_dir() {
                fs::remove_dir_all(path)?;
            } else {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    fn load_repo_state_from_commit(&self, commit: &Commit) -> VcsResult<()> {
        for (relative_path, blob) in &commit.files {
            let full_path = self.root.join(relative_path.clone().into_inner());

            if let Some(parent) = full_path.parent() {
                fs::create_dir_all(parent)?;
            }

            fs::write(&full_path, self.store.get_blob(&blob.hash)?)?
        }
        Ok(())
    }

    pub fn checkout(&mut self, branch_name: &str) -> VcsResult<()> {

        if self.head == branch_name {
            return Err(VcsError::Unknown("can not checkout on current branch".to_string()))
        }

        if self.initial_commit.is_none() {
            return Err(VcsError::NoInitialCommit);
        }

        let branch = self.get_branch(&branch_name.to_string())?;

        self.clear_working_dir()?;

        if let Some(commit_id) = &branch.head {

            let commit = self.get_commit(&commit_id)?;

            self.load_repo_state_from_commit(commit)?;
        }

        self.head = branch_name.to_string();
        Ok(())
    }


    //unstable
    pub fn checkout_to_commit(&mut self, commit_id: &str) -> VcsResult<()> {

        if self.initial_commit.is_none() {
            return Err(VcsError::NoInitialCommit);
        }

        let branch = self.current_branch_mut()?;

        branch.head = Some(commit_id.to_string());

        self.clear_working_dir()?;

        self.load_repo_state_from_commit(self.get_commit(&commit_id.to_string())?)?;


        Ok(())
    }


}


impl Repository {


    // merge logic:
    // current branch head commit - target - t
    // merge branch head commit - source - s
    // first common ancestor - a
    // if file exists in s and/or a added to merge commit
    // if file exists only in t and/or a  added to merge commit
    // if file exists in s and t:
    //      if exists in a:
    //         t == s : added to merge commit
    //         t == a ? s version added to merge commit : t version added to merge commit
    //         a != t and a != s : s version added to merge commit
    //      not exists in a: s version added to merge commit
    // -> source commit are preferred over target

    pub fn merge(&mut self, source_branch: &str,) -> VcsResult<()> {

        if self.initial_commit.is_none() {
            return Err(VcsError::NoInitialCommit);
        }

        let target_branch = self.head.clone();

        if target_branch == source_branch {
            return Err(VcsError::MergeError("Can not merge branch with itself".to_string()));
        }

        let target_head = self.get_branch(&target_branch)?.head.clone()
            .ok_or(VcsError::NoInitialCommit)?;

        let source_head = self.get_branch(&source_branch.to_string())?.head.clone()
            .ok_or(VcsError::NoInitialCommit)?;

        let ancestor_id = Self::find_common_ancestor(
            &self.commits,
            &target_head,
            &source_head
        )?;

        // fast-forward
        if ancestor_id == target_head {

            let source_head_commit = self.get_commit(&source_head)?;

            let id = format!("merge-c{}", self.commits.len() + 1);

            let merge_commit = Commit::clone_with(
                source_head_commit,
                id.clone(),
                format!("merge {}", source_branch),
                Some(target_head.clone()),
                Some(source_head.clone()),
            );

            self.load_repo_state_from_commit(&merge_commit)?;

            self.commits.insert(id.clone(), merge_commit);
            self.current_branch_mut()?.head = Some(id.clone());

            return Ok(());
        }

        let ancestor = self.get_commit(&ancestor_id)?;
        let target = self.get_commit(&target_head)?;
        let source = self.get_commit(&source_head)?;

        let files = Self::merge_files(ancestor, target, source)?;

        let id = format!("merge-c{}", self.commits.len() + 1);

        let commit = Commit::new(
            id.clone(),
            format!("merge {}", source_branch),
            Some(target_head.clone()),
            Some(source_head.clone()),
            files,
        );

        self.load_repo_state_from_commit(&commit)?;

        self.commits.insert(id.clone(), commit);
        self.current_branch_mut()?.head = Some(id.clone());


        Ok(())
    }

    fn merge_files(
        ancestor: &Commit,
        target: &Commit,
        source: &Commit,
    ) -> VcsResult<HashMap<NormalizedPath, FileBlob>> {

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
                    if t.hash == s.hash {
                        merged.insert(key.clone(), t.clone());
                    } else if a.hash == t.hash {
                        merged.insert(key.clone(), s.clone());
                    } else if a.hash == s.hash {
                        merged.insert(key.clone(), t.clone());
                    } else {
                        warn!("[MERGE WARN]: File {} exists in both branches, target branch file will be replaced by source branch file", key.display());
                        merged.insert(key.clone(), s.clone());
                    }
                }
                (None, Some(t), Some(s)) => {
                    if t.hash != s.hash {
                        warn!("[MERGE WARN]: File {} exists in both branches, target branch file will be replaced by source branch file", key.display());
                    }
                    merged.insert(key.clone(), s.clone());
                }

                _ => {}
            }
        }


        Ok(merged)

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
}

impl Repository {
    pub fn status(&self) -> VcsResult<RepoStatus> {

        let mut status = RepoStatus::default();

        let head_branch = self.get_branch(&self.head)?;

        let head_commit_id = head_branch.head
            .as_ref()
            .ok_or(VcsError::NoInitialCommit)?;

        let head_commit = self.get_commit(&head_commit_id)?;

        let commit_files = &head_commit.files;

        let commit_paths = commit_files.keys().collect::<HashSet<_>>();

        let fs_files = self.scan_dir()?;
        let fs_paths = fs_files.keys().collect::<HashSet<_>>();

        for file_path in fs_paths.difference(&commit_paths) {
            status.added.push((*file_path).clone());
        }

        for file_path in commit_paths.difference(&fs_paths) {
            status.deleted.push((*file_path).clone());
        }

        for file_path in commit_paths.intersection(&fs_paths) {
            if commit_files[file_path].size != fs_files[file_path].len() || commit_files[file_path].timestamp != fs_files[file_path].modified()? {
                status.modified.push((*file_path).clone());
            }
        }

        Ok(status)
    }
}


impl Repository {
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

        let commit = self.get_commit(&commit_id.to_string()).expect("Commit must exists in build tree function");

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
        print_tree(&tree)?;

        Ok(())
    }
}