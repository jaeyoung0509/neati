//! Positive format evidence for generated framework output.
use super::*;

pub(in crate::temporary_storage) fn verify_framework(
    environment: &PlatformEnvironment,
    path: &Path,
    kind: neati_core::domain::storage::FrameworkGeneratedKind,
    cancel: &AtomicBool,
) -> Result<String, String> {
    use neati_core::domain::storage::FrameworkGeneratedKind;
    use std::io::Read;
    use std::rc::Rc;
    if kind.is_whole() {
        return verify_whole_framework(environment, path, kind, cancel);
    }
    let uid = environment
        .current_user_id()
        .ok_or("Current-user ownership could not be established")?;
    let root = open_root(path)?;
    let device = root
        .metadata()
        .map_err(|_| "Framework metadata unavailable")?
        .dev();
    let mut tree = Tree::new();
    tree.walk(&root, Path::new(""), 0, device, uid, cancel);
    if let Some(reason) = tree.reason {
        return Err(reason);
    }
    let fingerprint = crate::digest_hex(tree.hash.finalize());
    // Folders wait by name under their open parent. Holding each one open
    // would run out of descriptors in a project with many routes.
    let mut pending: Vec<(Rc<File>, Option<std::ffi::OsString>, PathBuf)> =
        vec![(Rc::new(root), None, PathBuf::new())];
    let mut checked = 0usize;
    let mut positive_types = 0usize;
    let started = Instant::now();
    while let Some((parent, own_name, relative)) = pending.pop() {
        let directory = match own_name {
            Some(name) => Rc::new(open_child(&parent, &name, true)?),
            None => parent,
        };
        let (children, truncated) = names(&directory, 8192)?;
        if truncated {
            return Err("The generated-format inspection reached its entry budget.".into());
        }
        for name in children {
            if cancel.load(Ordering::Relaxed) || started.elapsed() > UNIT_TIME || checked >= 8192 {
                return Err(
                    "Generated-format inspection was cancelled or exceeded its budget.".into(),
                );
            }
            let child = open_child(&directory, &name, false)?;
            let metadata = child
                .metadata()
                .map_err(|_| "Generated entry unavailable")?;
            let child_relative = relative.join(&name);
            let own_name = name;
            let name = own_name.to_string_lossy();
            if metadata.is_dir() {
                if child_relative.components().count() > 32 {
                    return Err("The generated layout is deeper than the verified contract.".into());
                }
                if kind == FrameworkGeneratedKind::NextWebpackCache
                    && (relative != Path::new("")
                        || ![
                            "client-development",
                            "server-development",
                            "edge-server-development",
                            "client-production",
                            "server-production",
                            "edge-server-production",
                            "client-development-fallback",
                        ]
                        .contains(&name.as_ref()))
                {
                    return Err(
                        "The Webpack cache layout is unverified; cleanup is unavailable.".into(),
                    );
                }
                pending.push((directory.clone(), Some(own_name.clone()), child_relative));
                continue;
            }
            checked += 1;
            if !metadata.is_file() || metadata.nlink() != 1 || metadata.mode() & 0o111 != 0 {
                return Err(
                    "Generated cleanup refuses executable, linked or special entries.".into(),
                );
            }
            let mut file = child;
            match kind {
                FrameworkGeneratedKind::NextWebpackCache => {
                    let stem = name
                        .strip_suffix(".pack")
                        .or_else(|| name.strip_suffix(".pack.old"))
                        .ok_or(
                            "Compressed or unknown Webpack cache formats remain observation-only",
                        )?;
                    if stem != "index" && !stem.bytes().all(|c| c.is_ascii_hexdigit()) {
                        return Err("The Webpack payload name is unverified.".into());
                    }
                    let mut header = [0u8; 8];
                    file.read_exact(&mut header)
                        .map_err(|_| "Webpack cache header is incomplete")?;
                    let count = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
                    if count == 0 || count > 8192 {
                        return Err("The Webpack header exceeds the verified contract.".into());
                    }
                    let mut bytes = header.to_vec();
                    bytes.resize(8 + count * 4, 0);
                    file.read_exact(&mut bytes[8..])
                        .map_err(|_| "Webpack section table is incomplete")?;
                    if !neati_core::domain::storage::supported_webpack_pack(&bytes, metadata.len())
                    {
                        return Err("The Webpack payload is not a verified v1 pack.".into());
                    }
                }
                FrameworkGeneratedKind::SvelteKitTypes => {
                    if metadata.len() > 1024 * 1024 {
                        return Err(
                            "The generated type metadata exceeds the supported size.".into()
                        );
                    }
                    if name == "$types.d.ts" {
                        let mut prefix = vec![0u8; metadata.len().min(512) as usize];
                        file.read_exact(&mut prefix)
                            .map_err(|_| "Generated type data is unreadable")?;
                        if !prefix.starts_with(b"import type * as Kit from '@sveltejs/kit';")
                            || !String::from_utf8_lossy(&prefix).contains("type RouteParams")
                        {
                            return Err(
                                "The SvelteKit type-generation contract is unverified.".into()
                            );
                        }
                        positive_types += 1;
                    } else if name == "route_meta_data.json" && relative == Path::new("") {
                        let mut bytes = vec![];
                        file.take(1024 * 1024 + 1)
                            .read_to_end(&mut bytes)
                            .map_err(|_| "Generated route metadata unreadable")?;
                        let metadata: serde_json::Value = serde_json::from_slice(&bytes)
                            .map_err(|_| "Generated route metadata is not JSON")?;
                        if !metadata.as_object().is_some_and(|routes| {
                            routes.values().all(|value| {
                                value.as_array().is_some_and(|entries| {
                                    entries.iter().all(serde_json::Value::is_string)
                                })
                            })
                        }) {
                            return Err("The generated route metadata layout is unknown.".into());
                        }
                    } else {
                        return Err("Unknown or proxy type layouts remain observed; cleanup is unavailable.".into());
                    }
                }
                FrameworkGeneratedKind::SvelteKitOutput | FrameworkGeneratedKind::NextOutput => {
                    unreachable!("whole contracts use their own bounded inspector")
                }
            }
        }
    }
    if checked == 0 || (kind == FrameworkGeneratedKind::SvelteKitTypes && positive_types == 0) {
        return Err("No positive generated-format evidence was found.".into());
    }
    // Hold the root identity throughout and reject a concurrently changed
    // tree after the bounded positive-format pass.
    let root = open_root(path)?;
    let mut final_tree = Tree::new();
    final_tree.walk(&root, Path::new(""), 0, device, uid, cancel);
    if final_tree.reason.is_some() || crate::digest_hex(final_tree.hash.finalize()) != fingerprint {
        return Err("Generated contents changed during verification.".into());
    }
    Ok(fingerprint)
}

fn verify_whole_framework(
    environment: &PlatformEnvironment,
    path: &Path,
    kind: neati_core::domain::storage::FrameworkGeneratedKind,
    cancel: &AtomicBool,
) -> Result<String, String> {
    use neati_core::domain::storage::FrameworkGeneratedKind;
    use std::io::Read;
    let uid = environment
        .current_user_id()
        .ok_or("Current-user identity unavailable")?;
    let root = open_root(path)?;
    let device = root
        .metadata()
        .map_err(|_| "Framework root unreadable")?
        .dev();
    let mut before = Tree::new();
    before.walk(&root, Path::new(""), 0, device, uid, cancel);
    if let Some(reason) = before.reason {
        return Err(reason);
    }
    let fingerprint = crate::digest_hex(before.hash.finalize());
    let (children, truncated) = names(&root, 32)?;
    if truncated {
        return Err("Whole framework metadata exceeds its layout budget.".into());
    }
    let mut positive = false;
    for name in children {
        if cancel.load(Ordering::Relaxed) {
            return Err("Framework verification was cancelled.".into());
        }
        let name_text = name
            .to_str()
            .ok_or("Ambiguous framework names are protected")?;
        let child = open_child(&root, &name, false)?;
        let metadata = child.metadata().map_err(|_| "Framework entry unreadable")?;
        if metadata.is_file() && (metadata.nlink() != 1 || metadata.mode() & 0o111 != 0) {
            return Err("Whole generated outputs refuse executable or hard-linked files.".into());
        }
        match (kind, name_text, metadata.is_dir()) {
            (FrameworkGeneratedKind::SvelteKitOutput, "types", true) => {
                verify_framework(environment, &path.join(&name), FrameworkGeneratedKind::SvelteKitTypes, cancel)?;
                // Whole authority attests every file, including full type
                // bodies. The existing generated-child contract remains
                // separate; an unknown route variant cannot expand it into
                // authority over the parent output.
                let (entries, overflow) = names(&child, 3)?;
                if overflow || entries != [std::ffi::OsString::from("route_meta_data.json"), std::ffi::OsString::from("src")] {
                    return Err("This whole sync route layout is unverified.".into());
                }
                let src = open_child(&child, std::ffi::OsStr::new("src"), true)?;
                let routes = open_child(&src, std::ffi::OsStr::new("routes"), true)?;
                if names(&src, 2)?.0 != [std::ffi::OsString::from("routes")]
                    || names(&routes, 2)?.0 != [std::ffi::OsString::from("$types.d.ts")] {
                    return Err("This whole sync route layout is unverified.".into());
                }
                for (directory, filename, expected) in [
                    (&child, "route_meta_data.json", "bd321925d3b07346350ddea68825ccef96a8cf32"),
                    (&routes, "$types.d.ts", "0e4d4cef58b6ddd5d067d35a0b4775ebc550a02d"),
                ] {
                    let file = open_child(directory, std::ffi::OsStr::new(filename), false)?;
                    if file.metadata().map_err(|_| "Generated route metadata unreadable")?.len() > 1024 * 1024 {
                        return Err("Generated route metadata exceeds its bound.".into());
                    }
                    let mut bytes = Vec::new(); file.take(1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|_| "Generated route metadata unreadable")?;
                    if crate::digest_hex(Sha1::digest(&bytes)) != expected {
                        return Err("This complete generated route variant is unverified; the whole output stays observed.".into());
                    }
                }
                positive = true;
            }
            (FrameworkGeneratedKind::NextOutput, "cache", true) => {
                let (cache_entries, overflow) = names(&child, 2)?;
                if overflow || cache_entries != [std::ffi::OsString::from("webpack")] {
                    return Err("Next data/fetch/image/offline or unknown caches remain protected.".into());
                }
                verify_framework(environment, &path.join("cache/webpack"), FrameworkGeneratedKind::NextWebpackCache, cancel)?;
                positive = true;
            }
            (FrameworkGeneratedKind::NextOutput, "package.json", false) => {
                if metadata.len() > 4096 { return Err("The generated package marker exceeds its bound.".into()); }
                let mut bytes = Vec::new();
                child.take(4097).read_to_end(&mut bytes).map_err(|_| "Generated package marker unreadable")?;
                serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|_| "Generated package marker is not JSON")?;
                let value = neati_core::domain::storage::static_framework_config(std::str::from_utf8(&bytes).map_err(|_| "Generated package marker is not UTF-8")?)
                    .ok_or("Unknown Next package marker is protected")?;
                if value != serde_json::json!({"type":"commonjs"}) { return Err("Unknown Next package marker is protected.".into()); }
            }
            (FrameworkGeneratedKind::SvelteKitOutput, "tsconfig.json", false) => {
                if metadata.len() > 64 * 1024 { return Err("The generated tsconfig exceeds its bound.".into()); }
                let mut bytes = Vec::new();
                child.take(64 * 1024 + 1).read_to_end(&mut bytes).map_err(|_| "Generated tsconfig unreadable")?;
                serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|_| "Generated tsconfig is not JSON")?;
                let value = neati_core::domain::storage::static_framework_config(std::str::from_utf8(&bytes).map_err(|_| "Generated tsconfig is not UTF-8")?)
                    .ok_or("Unknown or authored tsconfig is protected")?;
                // The inert config allowlist permits no custom files,
                // aliases or tsconfig transformer. Check every option and
                // path from the recorded 2.37.1 default writer.
                let generated = value == serde_json::json!({
                    "compilerOptions": {
                        "paths": {"$app/types": ["./types/index.d.ts"]},
                        "rootDirs": ["..", "./types"], "verbatimModuleSyntax": true,
                        "isolatedModules": true, "lib": ["esnext", "DOM", "DOM.Iterable"],
                        "moduleResolution": "bundler", "module": "esnext", "noEmit": true, "target": "esnext"
                    },
                    "include": ["ambient.d.ts", "non-ambient.d.ts", "./types/**/$types.d.ts",
                        "../vite.config.js", "../vite.config.ts", "../src/**/*.js", "../src/**/*.ts",
                        "../src/**/*.svelte", "../tests/**/*.js", "../tests/**/*.ts", "../tests/**/*.svelte"],
                    "exclude": ["../node_modules/**", "../src/service-worker.js", "../src/service-worker/**/*.js",
                        "../src/service-worker.ts", "../src/service-worker/**/*.ts", "../src/service-worker.d.ts",
                        "../src/service-worker/**/*.d.ts"]
                });
                if !generated { return Err("The generated SvelteKit tsconfig format is unverified.".into()); }
            }
            (FrameworkGeneratedKind::SvelteKitOutput, "ambient.d.ts" | "non-ambient.d.ts", false) => {
                let mut bytes = Vec::new();
                child.take(64 * 1024 + 1).read_to_end(&mut bytes).map_err(|_| "Generated declarations unreadable")?;
                let expected = if name_text == "ambient.d.ts" { "59a82452fa3e49b9f33d7a129ee075c50db0a23f" }
                    else { "7d0ac5229014f84b6ae06ce68d8d909fd087348b" };
                // A banner can hide appended authored content. Only the
                // complete recorded declaration variant is authority.
                // Other env/route variants retain their observed bytes.
                if bytes.len() > 64 * 1024
                    || crate::digest_hex(Sha1::digest(&bytes)) != expected
                {
                    return Err("This generated declaration variant is unverified; the whole output stays observed.".into());
                }
            }
            _ => return Err("Deployment, offline, authored or unknown output entries remain protected; choose a verified generated child instead.".into()),
        }
    }
    if !positive {
        return Err("A whole default output needs positive generated-tree evidence.".into());
    }
    let rebound = open_root(path)?;
    let mut after = Tree::new();
    after.walk(&rebound, Path::new(""), 0, device, uid, cancel);
    if after.reason.is_some() || crate::digest_hex(after.hash.finalize()) != fingerprint {
        return Err("The whole framework output changed during verification.".into());
    }
    Ok(fingerprint)
}
