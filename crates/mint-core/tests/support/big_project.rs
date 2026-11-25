//! A generated project of any size, for cost measurements and load tests.
//!
//! Every class has three fields, a signal, three methods and two static
//! functions. Class `n` calls class `n - 1` and class `n / 10`, so an edit to
//! one class has both a near dependent and a few far ones, and the files are
//! spread over folders of fifty.
#![allow(dead_code)]
use std::path::{Path, PathBuf};

pub const CONFIG: &str = "src = src\nout = out\nproject = default.project.json\ncache = .mint\ndefaultSide = shared\nbootstrap = false\n";
pub const PROJECT: &str = r#"{"name":"G","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;

pub fn class_name(index: usize) -> String {
    format!("C{index:04}")
}

/// Path of class `index` relative to the project root.
pub fn class_path(index: usize) -> PathBuf {
    Path::new("src")
        .join(format!("g{:02}", index / 50))
        .join(format!("{}.mint", class_name(index)))
}

/// The text of class `index`. `revision` changes one function body and
/// nothing else, so two revisions have the same interface.
pub fn class_text(index: usize, revision: usize) -> String {
    let name = class_name(index);
    let near = if index > 0 {
        format!("{}.Twice(x) + 1", class_name(index - 1))
    } else {
        "x * 2".to_owned()
    };
    let far = if index >= 10 {
        format!("{}.Twice(x)", class_name(index / 10))
    } else {
        "x".to_owned()
    };
    format!(
        "className {name}\n\nvar count: number = 0\nvar label: string = \"c{index}\"\nvar history: {{number}} = {{}}\nsignal Changed(value: number)\n\nfunc Bump(amount: number): number\n    count += amount\n    table.insert(history, count)\n    Changed:Fire(count)\n    return count\nend\n\nfunc Label(): string\n    return label .. tostring(count)\nend\n\nfunc Total(): number\n    local sum = {revision}\n    for _, value in history do\n        sum += value\n    end\n    return sum\nend\n\nstatic func Twice(x: number): number\n    return {near}\nend\n\nstatic func Far(x: number): number\n    return {far}\nend\n"
    )
}

/// Write a project of `classes` classes into `root` (which is replaced).
pub fn write(root: &Path, classes: usize) {
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("mint.config"), CONFIG).unwrap();
    std::fs::write(root.join("default.project.json"), PROJECT).unwrap();
    for index in 0..classes {
        let path = root.join(class_path(index));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, class_text(index, 0)).unwrap();
    }
}
