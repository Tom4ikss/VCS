#![cfg(test)]




pub mod repository_tests {

    use std::fs;
    //use std::io;
    use std::path::PathBuf;
    //use std::path::Path;
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};
    use crate::Repository;



    fn temp_repo_path() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();

        let path = std::env::temp_dir().join(format!("vcs_test_{}", nanos));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn init_creates_repository_structure() {
        let path = temp_repo_path();

        // cleanup на случай, если тест падал раньше
        let _ = fs::remove_dir_all(&path);

        let repo = Repository::init(path.clone())
            .expect("Repository init failed");

        // root существует
        assert!(repo.root.exists());
        assert!(repo.root.is_dir());

        // .vcs существует
        let vcs_dir = repo.root.join(".vcs");
        assert!(vcs_dir.exists());
        assert!(vcs_dir.is_dir());

        // ветка main существует
        assert!(repo.branches.contains_key("main"));

        // head указывает на main
        assert_eq!(repo.head, "main");

        // коммитов нет
        assert!(repo.commits.is_empty());

        // cleanup
        fs::remove_dir_all(&path).unwrap();
    }

    #[test]
    fn init_does_not_fail_if_directory_already_exists() {
        let path = temp_repo_path();

        fs::create_dir_all(&path).unwrap();

        let repo = Repository::init(path.clone())
            .expect("Init should work on existing directory");

        assert!(repo.root.exists());
        assert!(repo.root.join(".vcs").exists());

        fs::remove_dir_all(&path).unwrap();
    }


    fn create_file(path: &PathBuf, content: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn collect_files_reads_all_files_except_vcs() {
        let root = temp_repo_path();
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        // .vcs directory
        fs::create_dir(root.join(".vcs")).unwrap();
        create_file(&root.join(".vcs/HEAD"), "main");

        // real files
        create_file(&root.join("README.md"), "hello");
        create_file(&root.join("src/main.rs"), "fn main() {}");

        let repo = Repository {
            root: root.clone(),
            branches: HashMap::new(),
            head: "main".to_string(),
            commits: HashMap::new(),
            initial_commit: None,
        };

        let files = repo.collect_files().expect("collect_files failed");

        assert_eq!(files.len(), 2);
        assert!(files.contains_key("README.md"));
        assert!(files.contains_key("src\\main.rs"));

        assert_eq!(files["README.md"], "hello");
        assert_eq!(files["src\\main.rs"], "fn main() {}");

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn collect_files_returns_relative_paths() {
        let root = temp_repo_path();
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        create_file(&root.join("dir/file.txt"), "data");

        let repo = Repository {
            root: root.clone(),
            branches: HashMap::new(),
            head: "main".to_string(),
            commits: HashMap::new(),
            initial_commit: None,
        };

        let files = repo.collect_files().unwrap();

        assert!(files.contains_key("dir\\file.txt"));
        for key in files.keys() {
            assert!(!key.contains(root.to_string_lossy().as_ref()));
        }

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn collect_files_ignores_vcs_directory_recursively() {
        let root = temp_repo_path();
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        fs::create_dir_all(root.join(".vcs/objects")).unwrap();
        create_file(&root.join(".vcs/objects/blob"), "should not be read");

        create_file(&root.join("file.txt"), "valid");

        let repo = Repository {
            root: root.clone(),
            branches: HashMap::new(),
            head: "main".to_string(),
            commits: HashMap::new(),
            initial_commit: None,
        };

        let files = repo.collect_files().unwrap();

        assert_eq!(files.len(), 1);
        assert!(files.contains_key("file.txt"));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn commit_creates_snapshot() {
        let root = temp_repo_path();

        // init repo
        let mut repo = Repository::init(root.clone()).unwrap();

        // создаём файл
        let file_path = root.join("file.txt");
        fs::write(&file_path, "hello").unwrap();

        // commit
        let commit_id = repo.commit("initial").unwrap();

        // проверяем commit
        let commit = repo.commits.get(&commit_id).unwrap();
        assert_eq!(commit.message, "initial");
        assert_eq!(commit.files.len(), 1);
        assert_eq!(
            commit.files.get("file.txt").unwrap().content,
            "hello"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn checkout_restores_files() {
        let root = temp_repo_path();

        let mut repo = Repository::init(root.clone()).unwrap();

        // file v1
        fs::write(root.join("a.txt"), "v1").unwrap();
        repo.commit("v1").unwrap();

        // новая ветка
        repo.branch("feature").unwrap();
        repo.checkout("feature").unwrap();

        // file v2
        fs::write(root.join("a.txt"), "v2").unwrap();
        repo.commit("v2").unwrap();

        // checkout main
        repo.checkout("main").unwrap();

        let content = fs::read_to_string(root.join("a.txt")).unwrap();
        assert_eq!(content, "v1");

        fs::remove_dir_all(root).unwrap();
    }


    #[test]
    fn checkout_removes_extra_files() {
        let root = temp_repo_path();

        let mut repo = Repository::init(root.clone()).unwrap();

        fs::write(root.join("a.txt"), "data").unwrap();
        repo.commit("commit").unwrap();

        // создаём мусор
        fs::write(root.join("trash.txt"), "trash").unwrap();
        assert!(root.join("trash.txt").exists());

        // checkout
        repo.checkout("main").unwrap();

        assert!(!root.join("trash.txt").exists());

        fs::remove_dir_all(root).unwrap();
    }
    

    #[test]
    fn checkout_empty_branch_clears_fs() {
        let root = temp_repo_path();

        let mut repo = Repository::init(root.clone()).unwrap();

        repo.commit("initial").unwrap();

        repo.branch("empty").unwrap();

        fs::write(root.join("file.txt"), "data").unwrap();
        repo.commit("commit").unwrap();

        repo.checkout("empty").unwrap();

        assert!(!root.join("file.txt").exists());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn merge_adds_files_from_source() {
        let root = temp_repo_path();
        let mut repo = Repository::init(root.clone()).unwrap();

        // main commit
        fs::write(root.join("a.txt"), "main").unwrap();
        repo.commit("main commit").unwrap();

        // feature branch
        repo.branch("feature").unwrap();
        repo.checkout("feature").unwrap();

        fs::write(root.join("b.txt"), "feature").unwrap();
        repo.commit("feature commit").unwrap();

        // merge
        repo.checkout("main").unwrap();
        repo.merge("feature").unwrap();

        assert_eq!(
            fs::read_to_string(root.join("a.txt")).unwrap(),
            "main"
        );
        assert_eq!(
            fs::read_to_string(root.join("b.txt")).unwrap(),
            "feature"
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn merge_replaces_conflicting_file_with_source() {
        let root = temp_repo_path();
        let mut repo = Repository::init(root.clone()).unwrap();

        // main
        fs::write(root.join("file.txt"), "main").unwrap();
        repo.commit("main commit").unwrap();

        // feature
        repo.branch("feature").unwrap();
        repo.checkout("feature").unwrap();

        fs::write(root.join("file.txt"), "feature").unwrap();
        repo.commit("feature commit").unwrap();

        // merge
        repo.checkout("main").unwrap();
        repo.merge("feature").unwrap();

        let content = fs::read_to_string(root.join("file.txt")).unwrap();
        assert_eq!(content, "feature"); // source wins

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn merge_keeps_target_only_files() {
        let root = temp_repo_path();
        let mut repo = Repository::init(root.clone()).unwrap();

        // main
        fs::write(root.join("main.txt"), "main").unwrap();
        repo.commit("main commit").unwrap();

        // feature
        repo.branch("feature").unwrap();
        repo.checkout("feature").unwrap();

        fs::write(root.join("feature.txt"), "feature").unwrap();
        repo.commit("feature commit").unwrap();

        // merge
        repo.checkout("main").unwrap();
        repo.merge("feature").unwrap();

        assert!(root.join("main.txt").exists());
        assert!(root.join("feature.txt").exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn children_map_simple_chain() {

        let root = temp_repo_path();
        let mut repo = Repository::init(root.clone()).unwrap();

        repo.commit("c1").unwrap();
        repo.commit("c2").unwrap();
        repo.commit("c3").unwrap();

        let map = repo.build_children_map().unwrap();

        println!("{:?}", map);

        assert_eq!(map["main-c1"], vec!["main-c2"]);
        assert_eq!(map["main-c2"], vec!["main-c3"]);
    }


    #[test]
    fn current_returns_head_branch() {
        let repo = Repository::init(temp_repo_path()).unwrap();
        let current = repo.current().unwrap();

        assert_eq!(current, "main");
    }

}

pub mod branch_tests {

    use crate::branch::Branch;

    #[test]
    fn branch_creation() {
        let branch = Branch::new("main");
        assert_eq!(branch.name, "main");
        assert_eq!(branch.head, None);
    }


    #[test]
    fn branch_head_update() {
        let mut branch = Branch::new("dev");
        branch.head = Some("c1".to_string());
        assert_eq!(branch.head, Some("c1".to_string()));
    }


}

pub mod commit_tests {


    use crate::commit::{Commit, FileBlob};
    use std::collections::HashMap;
    use std::rc::Rc;


    #[test]
    fn commit_creation() {
        let files = HashMap::new();
        let commit = Commit::new(
            "c1".to_string(),
            "initial commit".to_string(),
            None,
            None,
            files.clone(),
        );

        assert_eq!(commit.id, "c1");
        assert_eq!(commit.message, "initial commit");
        assert_eq!(commit.parent, None);
        assert_eq!(commit.files.len(), 0);
    }

    #[test]
    fn commit_with_files() {
        let mut files = HashMap::new();
        files.insert(
            "file.txt".to_string(),
            Rc::new(FileBlob { content: "Hello".to_string() }),
        );

        let commit = Commit::new(
            "c2".to_string(),
            "added file".to_string(),
            None,
            None,
            files.clone(),
        );

        assert_eq!(commit.files.len(), 1);
        assert!(commit.files.contains_key("file.txt"));
        assert_eq!(commit.files["file.txt"].content, "Hello");
    }

}