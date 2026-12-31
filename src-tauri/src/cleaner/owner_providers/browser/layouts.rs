//! Where each Chromium-based browser keeps its profiles.

#[derive(Clone, Copy)]
pub(super) struct BrowserLayout {
    pub(super) key: &'static str,
    pub(super) label: &'static str,
    pub(super) relative: &'static str,
}

pub(super) const MAC_LAYOUTS: &[BrowserLayout] = &[
    BrowserLayout {
        key: "chrome",
        label: "Chrome",
        relative: "Google/Chrome",
    },
    BrowserLayout {
        key: "chrome-canary",
        label: "Chrome Canary",
        relative: "Google/Chrome Canary",
    },
    BrowserLayout {
        key: "brave",
        label: "Brave",
        relative: "BraveSoftware/Brave-Browser",
    },
    BrowserLayout {
        key: "edge",
        label: "Microsoft Edge",
        relative: "Microsoft Edge",
    },
    BrowserLayout {
        key: "edge-beta",
        label: "Microsoft Edge Beta",
        relative: "Microsoft Edge Beta",
    },
    BrowserLayout {
        key: "edge-dev",
        label: "Microsoft Edge Dev",
        relative: "Microsoft Edge Dev",
    },
    BrowserLayout {
        key: "edge-canary",
        label: "Microsoft Edge Canary",
        relative: "Microsoft Edge Canary",
    },
    BrowserLayout {
        key: "chromium",
        label: "Chromium",
        relative: "Chromium",
    },
    BrowserLayout {
        key: "vivaldi",
        label: "Vivaldi",
        relative: "Vivaldi",
    },
    BrowserLayout {
        key: "arc",
        label: "Arc",
        relative: "Arc/User Data",
    },
    BrowserLayout {
        key: "chrome-beta",
        label: "Chrome Beta",
        relative: "Google/Chrome Beta",
    },
    BrowserLayout {
        key: "chrome-dev",
        label: "Chrome Dev",
        relative: "Google/Chrome Dev",
    },
    BrowserLayout {
        key: "mcp-stable",
        label: "Chrome DevTools MCP",
        relative: "chrome-devtools-mcp/chrome-profile",
    },
    BrowserLayout {
        key: "mcp-beta",
        label: "Chrome DevTools MCP Beta",
        relative: "chrome-devtools-mcp/chrome-profile-beta",
    },
    BrowserLayout {
        key: "mcp-dev",
        label: "Chrome DevTools MCP Dev",
        relative: "chrome-devtools-mcp/chrome-profile-dev",
    },
    BrowserLayout {
        key: "mcp-canary",
        label: "Chrome DevTools MCP Canary",
        relative: "chrome-devtools-mcp/chrome-profile-canary",
    },
    BrowserLayout {
        key: "mcp-cli-stable",
        label: "Chrome DevTools MCP CLI",
        relative: "chrome-devtools-mcp-cli/chrome-profile",
    },
    BrowserLayout {
        key: "mcp-cli-beta",
        label: "Chrome DevTools MCP CLI Beta",
        relative: "chrome-devtools-mcp-cli/chrome-profile-beta",
    },
    BrowserLayout {
        key: "mcp-cli-dev",
        label: "Chrome DevTools MCP CLI Dev",
        relative: "chrome-devtools-mcp-cli/chrome-profile-dev",
    },
    BrowserLayout {
        key: "mcp-cli-canary",
        label: "Chrome DevTools MCP CLI Canary",
        relative: "chrome-devtools-mcp-cli/chrome-profile-canary",
    },
];

pub(super) const WINDOWS_LAYOUTS: &[BrowserLayout] = &[
    BrowserLayout {
        key: "chrome",
        label: "Chrome",
        relative: "Google/Chrome/User Data",
    },
    BrowserLayout {
        key: "chrome-canary",
        label: "Chrome Canary",
        relative: "Google/Chrome SxS/User Data",
    },
    BrowserLayout {
        key: "brave",
        label: "Brave",
        relative: "BraveSoftware/Brave-Browser/User Data",
    },
    BrowserLayout {
        key: "edge",
        label: "Microsoft Edge",
        relative: "Microsoft/Edge/User Data",
    },
    BrowserLayout {
        key: "edge-beta",
        label: "Microsoft Edge Beta",
        relative: "Microsoft/Edge Beta/User Data",
    },
    BrowserLayout {
        key: "edge-dev",
        label: "Microsoft Edge Dev",
        relative: "Microsoft/Edge Dev/User Data",
    },
    BrowserLayout {
        key: "edge-canary",
        label: "Microsoft Edge Canary",
        relative: "Microsoft/Edge SxS/User Data",
    },
    BrowserLayout {
        key: "chromium",
        label: "Chromium",
        relative: "Chromium/User Data",
    },
    BrowserLayout {
        key: "vivaldi",
        label: "Vivaldi",
        relative: "Vivaldi/User Data",
    },
    BrowserLayout {
        key: "arc",
        label: "Arc",
        relative: "TheBrowserCompany/Arc/User Data",
    },
];
