//! Files in a build folder that no build wrote.
//!
//! The name of a folder says what it should hold, not what a person put there.
//! One-button Clean and the worktree check both ask here, so neither takes a
//! note or a local setting along with the output around it. In doubt a file
//! counts as a person's: one of a type builds are not known to write, a
//! repository, and everything in a folder that cannot be looked through.

use super::{preselection, rules};
use crate::models::DeveloperArtifactKind as Kind;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Entries looked at before a folder counts as too large to look through.
const MOST_ENTRIES: usize = 20_000;
/// A longer list is not one anybody reads.
const MOST_NAMED: usize = 20;

/// What a build folder holds that no build wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ByHand {
    /// Paths below the folder, sorted. A folder ends in `/`.
    Named(Vec<String>),
    /// It cannot be read, or holds more than can be looked through or named.
    Unclear,
}

impl Default for ByHand {
    fn default() -> Self {
        Self::Named(Vec::new())
    }
}

impl ByHand {
    pub(crate) fn is_nothing(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a person who agreed to lose `agreed` agreed to all of this.
    pub(crate) fn is_within(&self, agreed: &Self) -> bool {
        match (self, agreed) {
            (_, Self::Unclear) => true,
            (Self::Unclear, Self::Named(_)) => false,
            (Self::Named(now), Self::Named(agreed)) => now.iter().all(|name| agreed.contains(name)),
        }
    }

    /// `None` when nobody can tell.
    pub(crate) fn names(&self) -> Option<&[String]> {
        match self {
            Self::Named(names) => Some(names),
            Self::Unclear => None,
        }
    }
}

/// Names only a tool gives a folder or a file. What is in one comes back by
/// itself.
const MADE_BY_TOOLS: &[&str] = &[
    "node_modules",
    "__pycache__",
    ".tox",
    ".nox",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".parcel-cache",
    ".angular",
    ".nx",
    ".cache",
    ".vite",
    ".zig-cache",
    ".stack-work",
    "dist-newstyle",
    "DerivedData",
    ".dart_tool",
    ".DS_Store",
    "Thumbs.db",
];

/// Folders builds and installs write to, with names people use as well.
const BUILD_FOLDERS: &[&str] = &[
    "target", "dist", "build", "out", "vendor", "coverage", ".venv", "venv", ".gradle", ".build",
    "zig-out", "_build", "deps", "obj", "Pods",
];

/// Whether a tool made `entry`, a path below a checkout, and makes it again.
pub(crate) fn is_made_by_a_tool(entry: &str) -> bool {
    entry
        .split('/')
        .any(|part| MADE_BY_TOOLS.contains(&part) || part.ends_with(".pyc"))
}

/// The [`BUILD_FOLDERS`] that `entry` is or lies in, outermost first. A path
/// that is a folder itself ends in `/`.
pub(crate) fn build_folders(entry: &str) -> impl Iterator<Item = &str> {
    entry.match_indices('/').filter_map(move |(end, _)| {
        let folder = &entry[..end];
        let name = folder.rsplit('/').next().unwrap_or(folder);
        BUILD_FOLDERS.contains(&name).then_some(folder)
    })
}

/// What `folder`, which was recognized as the output of `kind`, holds by hand.
pub(crate) fn in_output(folder: &Path, kind: Kind) -> ByHand {
    look_through(folder, Some(kind))
}

/// The same for one of the [`BUILD_FOLDERS`] of a checkout. Which tool wrote it
/// shows in the folder, or in the project around it.
pub(crate) fn in_build_folder(folder: &Path) -> ByHand {
    look_through(folder, maker(folder))
}

fn maker(folder: &Path) -> Option<Kind> {
    let is_file = |path: PathBuf| fs::symlink_metadata(path).is_ok_and(|it| it.is_file());
    let has = |name: &str| is_file(folder.join(name));
    if has("pyvenv.cfg") {
        return Some(Kind::PythonVenv);
    }
    if has("CMakeCache.txt") {
        return Some(Kind::CMakeBuild);
    }
    let (project, name) = (folder.parent()?, folder.file_name()?.to_string_lossy());
    // Composer, Go and CocoaPods: a folder of installed packages. Elsewhere
    // these files say nothing about the folders beside them.
    if (name == "vendor" && (has("autoload.php") || has("modules.txt")))
        || (name == "Pods" && has("Manifest.lock"))
    {
        return Some(Kind::ComposerVendor);
    }
    if preselection::holds_build_output(Kind::CargoTarget, folder) {
        return Some(Kind::CargoTarget);
    }
    if name == "build" && is_file(project.join("pubspec.yaml")) {
        return Some(Kind::FlutterTooling);
    }
    rules::recognize(project, &name)
        .map(|found| found.kind)
        .filter(|kind| preselection::holds_build_output(*kind, folder))
}

/// The tool that writes to `folder`, somewhere in the output of `kind`, as it
/// does to the output itself.
fn writer_in(folder: &Path, kind: Option<Kind>) -> Option<Kind> {
    match kind? {
        // One folder per target or platform.
        kind @ (Kind::CargoTarget | Kind::DotnetObj) => {
            Some(kind).filter(|kind| preselection::holds_build_output(*kind, folder))
        }
        // One folder per Android plugin, which Gradle builds.
        Kind::FlutterTooling => {
            fs::symlink_metadata(folder.join("intermediates")).ok()?;
            Some(Kind::GradleBuild)
        }
        _ => None,
    }
}

fn look_through(folder: &Path, kind: Option<Kind>) -> ByHand {
    let mut left = MOST_ENTRIES;
    let mut found = Vec::new();
    // Each folder with its path below the first one and the tool that writes
    // there: what Gradle calls `docs` is a person's folder anywhere else.
    let mut open = vec![(folder.to_path_buf(), String::new(), kind)];
    while let Some((folder, under, writer)) = open.pop() {
        let entries = match entries(&folder, &mut left) {
            Ok(entries) => entries,
            Err(Unlisted::Unreadable) if !under.is_empty() => {
                found.push(under);
                continue;
            }
            Err(_) => return ByHand::Unclear,
        };
        let names: HashSet<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        // Cargo and CMake leave these in each folder they build in.
        if !under.is_empty()
            && (names.contains(".cargo-lock") || names.contains("cmake_install.cmake"))
        {
            continue;
        }
        for entry in &entries {
            let name = entry.name.as_str();
            if MADE_BY_TOOLS.contains(&name) {
                continue;
            }
            if entry.is_folder {
                if is_a_product(name) || is_the_tools_own(name, writer) {
                    continue;
                }
                let under = format!("{under}{name}/");
                if fs::symlink_metadata(entry.path.join(".git")).is_ok() {
                    // Its commits may be nowhere else.
                    found.push(under);
                } else {
                    open.push((entry.path.clone(), under, writer_in(&entry.path, kind)));
                }
            } else if !is_built(name, kind, &names) && !is_program(&entry.path, name) {
                found.push(format!("{under}{name}"));
            }
        }
        if found.len() > MOST_NAMED {
            return ByHand::Unclear;
        }
    }
    found.sort();
    ByHand::Named(found)
}

struct Entry {
    name: String,
    path: PathBuf,
    is_folder: bool,
}

enum Unlisted {
    Unreadable,
    TooMany,
}

/// The files and folders in `folder`. A link, a pipe or a socket holds nothing
/// that is lost with it.
fn entries(folder: &Path, left: &mut usize) -> Result<Vec<Entry>, Unlisted> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder).map_err(|_| Unlisted::Unreadable)? {
        *left = left.checked_sub(1).ok_or(Unlisted::TooMany)?;
        let entry = entry.map_err(|_| Unlisted::Unreadable)?;
        let file_type = entry.file_type().map_err(|_| Unlisted::Unreadable)?;
        if file_type.is_dir() || file_type.is_file() {
            entries.push(Entry {
                name: entry.file_name().to_string_lossy().into_owned(),
                path: entry.path(),
                is_folder: file_type.is_dir(),
            });
        }
    }
    Ok(entries)
}

/// What a build hands over as one thing, and what Xcode keeps to make it.
fn is_a_product(name: &str) -> bool {
    [
        ".app",
        ".appex",
        ".build",
        ".bundle",
        ".dSYM",
        ".framework",
        ".swiftmodule",
        ".xcarchive",
        ".xcframework",
        ".xctest",
    ]
    .iter()
    .any(|end| name.len() > end.len() && name.ends_with(end))
}

/// Whether `writer` made a folder where it writes itself, so that whatever is
/// in it is output as well.
fn is_the_tools_own(name: &str, writer: Option<Kind>) -> bool {
    let own: &[&str] = match writer {
        Some(Kind::CargoTarget) => &[
            "debug",
            "release",
            "doc",
            "package",
            "tmp",
            "criterion",
            "nextest",
            "cargo-timings",
            "semver-checks",
            "llvm-cov",
            "miri",
            "rust-analyzer",
            "cxxbridge",
            "tests",
            "ui",
            "wasm-bindgen",
            "site",
            "dx",
        ],
        Some(Kind::GradleBuild) => &[
            "classes",
            "generated",
            "intermediates",
            "kotlin",
            "libs",
            "outputs",
            "reports",
            "resources",
            "test-results",
            "tmp",
            "distributions",
            "install",
            "scripts",
            "publications",
            "docs",
            "jacoco",
            "cache",
            "kspCaches",
            "snapshot",
            "compose",
            "js",
            "wasm",
            "bin",
            "xcode-frameworks",
            "cocoapods",
            "processedResources",
            "compileSync",
            "productionExecutable",
            "developmentExecutable",
            ".transforms",
            "extracted-include-protos",
            "extracted-protos",
            "pluginDescriptors",
            "pluginUnderTestMetadata",
        ],
        // One folder per Gradle version, and these beside them.
        Some(Kind::GradleCache) => {
            if name.starts_with(|first: char| first.is_ascii_digit()) {
                return true;
            }
            &[
                "buildOutputCleanup",
                "vcs-1",
                "configuration-cache",
                "kotlin",
                "noVersion",
                "nb-cache",
                "checksums",
                "expanded",
            ]
        }
        Some(Kind::MavenTarget) => &[
            "classes",
            "test-classes",
            "generated-sources",
            "generated-test-sources",
            "generated-resources",
            "maven-status",
            "maven-archiver",
            "maven-shared-archive-resources",
            "surefire-reports",
            "failsafe-reports",
            "dependency",
            "lib",
            "site",
            "antrun",
            "checkstyle",
            "protoc-dependencies",
            "protoc-plugins",
        ],
        Some(Kind::SbtTarget) => &[
            "streams",
            "global-logging",
            "task-temp-directory",
            "bg-jobs",
            "config-classes",
            "universal",
            "web",
        ],
        Some(Kind::ClojureTarget) => &[
            "classes",
            "stale",
            "cljs-tmp",
            "cljsbuild-compiler-0",
            "public",
        ],
        Some(Kind::CMakeBuild) => &[
            "CMakeFiles",
            "_deps",
            "Testing",
            "generated",
            "vcpkg_installed",
            "_CPack_Packages",
            ".cmake",
        ],
        Some(Kind::DotnetObj) => &["Debug", "Release"],
        Some(Kind::RubyBundle) => &["bundle"],
        // pip clones what somebody works on into `src`.
        Some(Kind::PythonVenv) => &[
            "bin", "etc", "include", "lib", "lib64", "man", "share", "Include", "Lib", "Scripts",
        ],
        Some(Kind::FlutterTooling) => &[
            "aot",
            "app",
            "flutter_assets",
            "host",
            "ios",
            "linux",
            "macos",
            "native_assets",
            "reports",
            "test_cache",
            "unit_test_assets",
            "web",
            "windows",
        ],
        // Nobody else makes a folder of this name, or each one in it is an
        // installed package.
        Some(
            Kind::ComposerVendor
            | Kind::SwiftBuild
            | Kind::ZigCache
            | Kind::HaskellStackWork
            | Kind::HaskellDistNewstyle
            | Kind::ElixirBuild
            | Kind::ElixirDeps
            | Kind::ErlangBuild,
        ) => return true,
        _ => &[],
    };
    own.contains(&name)
        || match writer {
            // rust-analyzer numbers its folders, sbt names them by version and
            // Flutter by a checksum.
            Some(Kind::CargoTarget) => name.starts_with("flycheck"),
            Some(Kind::SbtTarget) => name.starts_with("scala-"),
            Some(Kind::CMakeBuild) => name.ends_with("_autogen"),
            Some(Kind::GradleBuild | Kind::MavenTarget) => {
                name.starts_with("quarkus") || name.starts_with("spotless")
            }
            Some(Kind::FlutterTooling) => {
                name.len() == 32 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
            }
            _ => false,
        }
}

/// File types builds write.
const BUILT_TYPES: &[&str] = &[
    // Compiled code and what compilers keep beside it
    "a",
    "bc",
    "beam",
    "bin",
    "class",
    "crate",
    "d",
    "dex",
    "dia",
    "dill",
    "dll",
    "dwo",
    "dylib",
    "exe",
    "exp",
    "gch",
    "hi",
    "hie",
    "ilk",
    "jar",
    "la",
    "lib",
    "ll",
    "lo",
    "node",
    "o",
    "obj",
    "pch",
    "pcm",
    "pdb",
    "pyd",
    "rlib",
    "rmeta",
    "so",
    "swiftdoc",
    "wasm",
    // What builds remember
    "buildinfo",
    "cache",
    "info",
    "lock",
    "log",
    "pid",
    "probe",
    "stamp",
    "tag",
    "timestamp",
    "tmp",
    "tsbuildinfo",
    // Web pages and what they load
    "avif",
    "br",
    "cjs",
    "css",
    "eot",
    "gif",
    "gz",
    "htm",
    "html",
    "icns",
    "ico",
    "jpeg",
    "jpg",
    "js",
    "json",
    "map",
    "mjs",
    "otf",
    "plist",
    "png",
    "rsc",
    "svg",
    "ttf",
    "webmanifest",
    "webp",
    "woff",
    "woff2",
    "xml",
    "zst",
    // Packages
    "aab",
    "aar",
    "apk",
    "appimage",
    "blockmap",
    "bz2",
    "deb",
    "dmg",
    "ear",
    "egg",
    "gem",
    "ipa",
    "msi",
    "nupkg",
    "original",
    "pkg",
    "rpm",
    "tar",
    "tgz",
    "vsix",
    "war",
    "whl",
    "xz",
    "zip",
    // Test and profile reports
    "exec",
    "gcda",
    "gcno",
    "gcov",
    "lcov",
    "prof",
    "profdata",
    "profraw",
];

/// Files builds write whose type says nothing.
const BUILT_NAMES: &[&str] = &[
    ".assetsignore",
    ".gitignore",
    ".gitkeep",
    ".keep",
    ".last_build_id",
    ".lock",
    ".nojekyll",
    ".plxarc",
    "BUILD_ID",
    "CNAME",
    "_headers",
    "_redirects",
    "ads.txt",
    "builder-debug.yml",
    "builder-effective-config.yaml",
    "humans.txt",
    "latest-mac.yml",
    "llms-full.txt",
    "llms.txt",
    "modules.txt",
    "robots.txt",
    "security.txt",
];

/// Files only the tool behind `kind` writes, by their whole name.
fn is_the_tools_own_file(name: &str, kind: Option<Kind>) -> bool {
    match kind {
        Some(Kind::CMakeBuild) => {
            matches!(
                name,
                "Makefile" | ".ninja_deps" | ".ninja_log" | ".ninja_lock"
            )
        }
        Some(Kind::GradleBuild) => matches!(
            name,
            "resolvedMainClassName" | "resolvedMainTestClassName" | "quarkus-artifact.properties"
        ),
        Some(Kind::MavenTarget) => matches!(
            name,
            "checkstyle-cachefile"
                | "checkstyle-checker.properties"
                | "quarkus-artifact.properties"
        ),
        Some(Kind::SbtTarget) => name.starts_with(".history"),
        Some(Kind::ClojureTarget) => name == "repl-port",
        Some(Kind::SwiftBuild) => name.starts_with("build.db") || name.starts_with("manifest.db"),
        Some(Kind::HaskellStackWork) => name.starts_with("stack.sqlite3"),
        Some(Kind::PythonVenv) => name == "pyvenv.cfg",
        Some(Kind::ComposerVendor) => name == "autoload.php",
        _ => false,
    }
}

fn is_built(name: &str, kind: Option<Kind>, beside: &HashSet<&str>) -> bool {
    let lower = name.to_ascii_lowercase();
    if BUILT_NAMES.contains(&name)
        || is_the_tools_own_file(name, kind)
        || is_a_license(&lower)
        || lower.contains(".so.")
    {
        return true;
    }
    if [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|end| lower.ends_with(end))
    {
        return true;
    }
    // A name that only starts with a dot has no type.
    let Some((stem, file_type)) = lower.rsplit_once('.').filter(|(stem, _)| !stem.is_empty())
    else {
        return false;
    };
    match file_type {
        "json" | "plist" | "xml" => !holds_a_setting(stem),
        // Next.js writes the data of a page beside it.
        "txt" if stem.starts_with("__next") => true,
        "txt" => {
            beside.contains(format!("{}.html", &name[..stem.len()]).as_str())
                || (kind == Some(Kind::CMakeBuild)
                    && matches!(stem, "cmakecache" | "install_manifest"))
        }
        "cmake" | "h" | "hpp" | "ninja" | "pc" | "tcl" => kind == Some(Kind::CMakeBuild),
        "props" | "targets" => kind == Some(Kind::DotnetObj),
        "yaml" => kind == Some(Kind::SwiftBuild),
        _ => BUILT_TYPES.contains(&file_type),
    }
}

/// Builds copy the licenses of what they bundle.
fn is_a_license(lower: &str) -> bool {
    let starts = [
        "license",
        "licence",
        "notice",
        "copying",
        "third-party",
        "third_party",
        "thirdparty",
        "3rdpartylicenses",
    ];
    let text = [".txt", ".md", ".html"]
        .iter()
        .find_map(|end| lower.strip_suffix(end))
        .unwrap_or(lower);
    text.ends_with(".license")
        || (!text.contains('.') && starts.iter().any(|s| text.starts_with(s)))
}

/// `config.local.json` is a person's, whatever wrote the folder around it, and
/// so is the key of a deployed program.
fn holds_a_setting(stem: &str) -> bool {
    stem.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            matches!(
                word,
                "local"
                    | "secret"
                    | "secrets"
                    | "credential"
                    | "credentials"
                    | "private"
                    | "keypair"
            )
        })
}

/// A compiled program has no type in its name. Neither has a script someone
/// wrote, which starts with `#!`.
fn is_program(path: &Path, name: &str) -> bool {
    use std::io::Read;
    if name.trim_start_matches('.').contains('.') {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if !fs::symlink_metadata(path).is_ok_and(|it| it.permissions().mode() & 0o111 != 0) {
            return false;
        }
    }
    let mut start = [0u8; 2];
    neati_platform::file_ops::open_without_waiting(path)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok_and(|()| &start != b"#!")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, names: &[&str]) {
        for name in names {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
    }

    fn named(names: &[&str]) -> ByHand {
        ByHand::Named(names.iter().map(|name| name.to_string()).collect())
    }

    #[test]
    fn a_path_says_who_made_it_or_where_to_look() {
        for (entry, by_a_tool, folders) in [
            ("node_modules/", true, &[][..]),
            ("web/node_modules/a/notes.md", true, &[]),
            ("src/a.pyc", true, &[]),
            ("build/", false, &["build"]),
            ("web/dist/notes.md", false, &["web/dist"]),
            ("dist/vendor/a/", false, &["dist", "dist/vendor"]),
            // A file is no folder.
            ("out", false, &[]),
            (".env", false, &[]),
            ("builds/today.md", false, &[]),
        ] {
            assert_eq!(is_made_by_a_tool(entry), by_a_tool, "{entry}");
            assert_eq!(build_folders(entry).collect::<Vec<_>>(), folders, "{entry}");
        }
    }

    #[test]
    fn a_web_build_is_output_and_a_note_in_it_is_not() {
        let temp = tempfile::tempdir().unwrap();
        let dist = temp.path().join("dist");
        write(
            &dist,
            &[
                "index.html",
                "index.txt",
                "assets/index-B1x.js",
                "assets/index-B1x.js.map",
                "assets/logo.svg",
                "assets/vendor.js.LICENSE.txt",
                "types/index.d.ts",
                "robots.txt",
                "_redirects",
                "manifest.json",
                "LICENSE",
            ],
        );
        assert!(
            in_build_folder(&dist).is_nothing(),
            "{:?}",
            in_build_folder(&dist)
        );
        write(
            &dist,
            &[
                "notes.md",
                "assets/plan.txt",
                ".env",
                "config.local.json",
                "license.key",
                "release.sh",
            ],
        );
        assert_eq!(
            in_build_folder(&dist),
            named(&[
                ".env",
                "assets/plan.txt",
                "config.local.json",
                "license.key",
                "notes.md",
                "release.sh",
            ])
        );
    }

    #[test]
    fn what_cargo_makes_is_its_own_and_a_plan_beside_it_is_not() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("target");
        write(
            &target,
            &[
                "CACHEDIR.TAG",
                ".rustc_info.json",
                "debug/build/app/out/readme.md",
                "package/app-1.0.0/README.md",
                // A profile and a target of its own.
                "bench/.cargo-lock",
                "bench/examples/readme.md",
                "aarch64-apple-darwin/CACHEDIR.TAG",
                "aarch64-apple-darwin/release/app.txt",
                "flycheck0/stdout",
                "build.log",
            ],
        );
        assert!(in_output(&target, Kind::CargoTarget).is_nothing());
        assert!(in_build_folder(&target).is_nothing());
        write(
            &target,
            &[
                "plan.txt",
                "research/2026/plan.md",
                "deploy/app-keypair.json",
            ],
        );
        assert_eq!(
            in_output(&target, Kind::CargoTarget),
            named(&[
                "deploy/app-keypair.json",
                "plan.txt",
                "research/2026/plan.md"
            ])
        );
    }

    #[test]
    fn cmake_generates_sources_in_the_folders_it_builds_in() {
        let temp = tempfile::tempdir().unwrap();
        let build = temp.path().join("build");
        write(
            &build,
            &[
                "CMakeCache.txt",
                "CMakeFiles/TargetDirectories.txt",
                "Makefile",
                "cmake_install.cmake",
                "config.h",
                "src/cmake_install.cmake",
                "src/message.pb.cc",
                "app_autogen/mocs_compilation.cpp",
            ],
        );
        assert!(
            in_build_folder(&build).is_nothing(),
            "{:?}",
            in_build_folder(&build)
        );
        write(&build, &["sketch.cpp", "toolbox/notes.txt"]);
        assert_eq!(
            in_build_folder(&build),
            named(&["sketch.cpp", "toolbox/notes.txt"])
        );
    }

    /// What each tool leaves in its output, as it is found on disk.
    #[test]
    fn what_each_tool_leaves_behind_is_output() {
        for (kind, folder, output) in [
            (
                Kind::CMakeBuild,
                "build",
                &[
                    "CMakeCache.txt",
                    ".ninja_deps",
                    ".ninja_log",
                    "build.ninja",
                    "compile_commands.json",
                    "cmake_install.cmake",
                    "CTestTestfile.cmake",
                    "libcore.a",
                ][..],
            ),
            (
                Kind::GradleBuild,
                "build",
                &[
                    "resolvedMainClassName",
                    "libs/app.jar",
                    "extracted-include-protos/main/google/type/date.proto",
                    "pluginDescriptors/com.example.app.properties",
                    ".transforms/9f0c/results.bin",
                    "spotless/spotlessJava/src/App.java",
                    "quarkus-build/gen/quarkus-application.dat",
                ],
            ),
            (
                Kind::MavenTarget,
                "target",
                &[
                    "checkstyle-cachefile",
                    "checkstyle-checker.xml",
                    "quarkus-artifact.properties",
                    "quarkus/bootstrap/test-app-model.dat",
                    "maven-status/maven-compiler-plugin/inputFiles.lst",
                    "app-1.0.jar.original",
                ],
            ),
            (
                Kind::SbtTarget,
                "target",
                &[
                    ".history",
                    ".history3",
                    "streams/out",
                    "scala-3.3.1/app_3.jar",
                ],
            ),
            (
                Kind::SwiftBuild,
                ".build",
                &[
                    "build.db",
                    "debug.yaml",
                    "workspace-state.json",
                    "checkouts/swift-log/README.md",
                ],
            ),
            (
                Kind::HaskellStackWork,
                ".stack-work",
                &[
                    "stack.sqlite3",
                    "stack.sqlite3.pantry-write-lock",
                    "dist/build.txt",
                ],
            ),
            (
                Kind::DotnetObj,
                "obj",
                &[
                    "project.assets.json",
                    "app.csproj.nuget.g.props",
                    "Debug/net8.0/app.AssemblyInfo.cs",
                    "x64/Debug/net8.0/app.AssemblyInfo.cs",
                ],
            ),
        ] {
            let temp = tempfile::tempdir().unwrap();
            let folder = temp.path().join(folder);
            write(&folder, output);
            assert_eq!(in_output(&folder, kind), ByHand::default(), "{kind:?}");
            write(&folder, &["plan.md"]);
            assert_eq!(in_output(&folder, kind), named(&["plan.md"]), "{kind:?}");
        }
    }

    /// `docs` is Gradle's in its `build`, and a person's in what they put there.
    #[test]
    fn a_tools_folder_name_counts_only_where_that_tool_writes() {
        for (kind, root, trace, notes) in [
            (
                Kind::GradleBuild,
                "build",
                "classes/App.class",
                &["handoff/docs/plan.md", "handoff/scripts/run.sh"][..],
            ),
            (
                Kind::CargoTarget,
                "target",
                "CACHEDIR.TAG",
                &[
                    "research/doc/plan.md",
                    "research/package/plan.md",
                    "research/tests/plan.md",
                    "research/ui/plan.md",
                ],
            ),
            (
                Kind::MavenTarget,
                "target",
                "classes/App.class",
                &["handoff/site/plan.md"],
            ),
            (
                Kind::CMakeBuild,
                "build",
                "CMakeCache.txt",
                &["handoff/generated/plan.md"],
            ),
        ] {
            let temp = tempfile::tempdir().unwrap();
            let folder = temp.path().join(root);
            write(&folder, &[trace]);
            write(&folder, notes);
            assert_eq!(in_output(&folder, kind), named(notes), "{kind:?}");
        }
    }

    #[test]
    fn a_flutter_build_holds_one_gradle_build_per_plugin_and_no_notes() {
        let temp = tempfile::tempdir().unwrap();
        let build = temp.path().join("build");
        write(temp.path(), &["pubspec.yaml"]);
        write(
            &build,
            &[
                ".last_build_id",
                "app/outputs/flutter-apk/app.apk",
                "app/outputs/mapping.txt",
                "ios/iphoneos/Runner.app/Info.plist",
                "3f0a9c1d2b4e5f60718293a4b5c6d7e8/outputs.txt",
                "path_provider_android/intermediates/manifest.txt",
                "path_provider_android/docs/index.txt",
            ],
        );
        assert_eq!(in_build_folder(&build), ByHand::default());
        write(&build, &["research/plan.md", "research/docs/plan.md"]);
        assert_eq!(
            in_build_folder(&build),
            named(&["research/docs/plan.md", "research/plan.md"])
        );
    }

    #[test]
    fn what_pip_clones_to_work_on_is_named() {
        let temp = tempfile::tempdir().unwrap();
        let venv = temp.path().join(".venv");
        write(
            &venv,
            &[
                "pyvenv.cfg",
                ".gitignore",
                "CACHEDIR.TAG",
                "bin/activate",
                "lib/python3.12/site-packages/flask/app.py",
            ],
        );
        assert_eq!(in_build_folder(&venv), ByHand::default());
        write(&venv, &["src/flask/.git/HEAD", "src/flask/app.py"]);
        assert_eq!(in_build_folder(&venv), named(&["src/flask/"]));
    }

    #[test]
    fn only_a_folder_for_packages_is_full_of_packages() {
        let temp = tempfile::tempdir().unwrap();
        for (folder, trace) in [
            ("vendor", "autoload.php"),
            ("vendor", "modules.txt"),
            ("Pods", "Manifest.lock"),
        ] {
            let root = temp.path().join(trace);
            let packages = root.join(folder);
            write(&packages, &[trace, "acme/lib/README.md"]);
            assert_eq!(in_build_folder(&packages), ByHand::default(), "{trace}");
            // The same file in some other output says nothing about it.
            let dist = root.join("dist");
            write(&dist, &[trace, "acme/lib/README.md"]);
            let found = in_build_folder(&dist);
            let names = found.names().unwrap();
            assert!(names.contains(&"acme/lib/README.md".to_string()), "{trace}");
        }
    }

    #[test]
    fn the_java_a_person_chose_is_no_gradle_cache() {
        let temp = tempfile::tempdir().unwrap();
        let gradle = temp.path().join(".gradle");
        write(
            &gradle,
            &[
                "8.10.2/fileHashes/fileHashes.bin",
                "8.10.2/gc.properties",
                "buildOutputCleanup/cache.properties",
                "vcs-1/gc.properties",
                "file-system.probe",
            ],
        );
        assert!(in_output(&gradle, Kind::GradleCache).is_nothing());
        write(&gradle, &["config.properties"]);
        assert_eq!(
            in_output(&gradle, Kind::GradleCache),
            named(&["config.properties"])
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_compiled_program_is_output_and_a_script_is_not() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let build = temp.path().join("build");
        fs::create_dir(&build).unwrap();
        for (name, content, mode) in [
            ("server", &b"\xcf\xfa\xed\xfe"[..], 0o755),
            ("deploy", b"#!/bin/sh\n", 0o755),
            ("todo", b"call back", 0o644),
        ] {
            fs::write(build.join(name), content).unwrap();
            fs::set_permissions(build.join(name), fs::Permissions::from_mode(mode)).unwrap();
        }
        std::os::unix::fs::symlink("/elsewhere/notes.md", build.join("link.md")).unwrap();
        assert_eq!(in_build_folder(&build), named(&["deploy", "todo"]));
    }

    #[test]
    fn a_repository_in_a_build_folder_is_named_whole() {
        let temp = tempfile::tempdir().unwrap();
        let out = temp.path().join("out");
        write(&out, &["experiment/.git/HEAD", "experiment/main.js"]);
        assert_eq!(in_build_folder(&out), named(&["experiment/"]));
    }

    #[cfg(unix)]
    #[test]
    fn what_cannot_be_looked_through_is_never_called_output() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let build = temp.path().join("build");
        write(&build, &["app.js", "closed/app.js"]);
        let closed = build.join("closed");
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        let found = in_build_folder(&build);
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(found, named(&["closed/"]));

        assert_eq!(in_build_folder(&temp.path().join("gone")), ByHand::Unclear);

        let many: Vec<String> = (0..=MOST_NAMED).map(|i| format!("note-{i}.md")).collect();
        write(&build, &many.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(in_build_folder(&build), ByHand::Unclear);
    }

    #[test]
    fn a_later_file_was_not_agreed_to() {
        let agreed = named(&["plan.txt"]);
        assert!(named(&[]).is_within(&agreed));
        assert!(named(&["plan.txt"]).is_within(&agreed));
        assert!(!named(&["plan.txt", "later.txt"]).is_within(&agreed));
        assert!(!ByHand::Unclear.is_within(&agreed));
        assert!(named(&["later.txt"]).is_within(&ByHand::Unclear));
    }
}
