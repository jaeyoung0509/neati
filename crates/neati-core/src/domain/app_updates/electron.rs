//! electron-updater's two small YAML files: `app-update.yml` in the app says
//! where to look, and `latest-mac.yml` there says what is newest. Only their
//! flat top-level `key: value` lines are read.

/// The address of the file that names the newest version.
pub fn feed_url(app_update: &str) -> Option<String> {
    let channel = value(app_update, "channel").unwrap_or("latest");
    if !is_plain(channel) {
        return None;
    }
    match value(app_update, "provider")? {
        "github" => {
            let (owner, repo) = (value(app_update, "owner")?, value(app_update, "repo")?);
            (is_plain(owner) && is_plain(repo) && value(app_update, "host").is_none()).then(|| {
                format!(
                    "https://github.com/{owner}/{repo}/releases/latest/download/{channel}-mac.yml"
                )
            })
        }
        "generic" => {
            let base = value(app_update, "url")?;
            // Macros such as `${arch}` are filled in by the app, not here.
            (base.starts_with("https://") && !base.contains(['$', '?', '#']))
                .then(|| format!("{}/{channel}-mac.yml", base.trim_end_matches('/')))
        }
        _ => None,
    }
}

pub fn newest_version(latest: &str) -> Option<&str> {
    value(latest, "version").filter(|version| version.len() <= 64)
}

fn value<'a>(yaml: &'a str, key: &str) -> Option<&'a str> {
    yaml.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?.trim();
        let value = value.trim_matches(['\'', '"']);
        (!value.is_empty()).then_some(value)
    })
}

/// One path segment and nothing else.
fn is_plain(name: &str) -> bool {
    !name.starts_with('.')
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feed_address_comes_from_the_apps_own_settings() {
        assert_eq!(
            feed_url("owner: getpaseo\nrepo: paseo\nprovider: github\nreleaseType: release\nchannel: latest\n").as_deref(),
            Some("https://github.com/getpaseo/paseo/releases/latest/download/latest-mac.yml")
        );
        assert_eq!(
            feed_url("provider: generic\nurl: https://example.com/manifest/\n").as_deref(),
            Some("https://example.com/manifest/latest-mac.yml")
        );
    }

    #[test]
    fn an_address_that_is_not_plain_https_is_refused() {
        for settings in [
            "provider: generic\nurl: http://example.com/x\n",
            "provider: generic\nurl: https://example.com/${arch}\n",
            "provider: github\nowner: ../a\nrepo: b\n",
            "provider: github\nowner: a/b\nrepo: b\n",
            "provider: github\nowner: a\nrepo: b\nhost: git.example.com\n",
            "provider: s3\nbucket: x\n",
            "url: https://example.com\n",
        ] {
            assert_eq!(feed_url(settings), None, "{settings}");
        }
    }

    #[test]
    fn only_the_top_level_version_counts() {
        assert_eq!(
            newest_version("files:\n  - url: a\n    version: 9\nversion: '1.4.2'\npath: x\n"),
            Some("1.4.2")
        );
        assert_eq!(newest_version("<html>"), None);
    }
}
