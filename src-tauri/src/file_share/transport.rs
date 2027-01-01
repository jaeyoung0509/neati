//! How a share reaches people: this Mac's private address, a listener, and
//! the `cloudflared` the person installed.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use neati_core::domain::share::ShareToken;
use neati_platform::file_share::{InboxFolder, InboxListener, ShareListener, ShareOffer};
use neati_platform::PlatformEnvironment;

use crate::services::ports::PortFuture;

/// Set once by a person who stops a share while it is still starting.
#[derive(Debug, Clone, Default)]
pub struct StartCancel(Arc<AtomicBool>);

impl StartCancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// A running tunnel, whichever program carries it.
pub trait RunningTunnel: Send {
    /// The public address, without a path.
    fn url(&self) -> String;
    /// Resolves when the program is gone.
    fn ended(&self) -> PortFuture<'static, ()>;
    /// Ends the program. Blocks for a moment.
    fn stop(&mut self);
}

pub trait ShareTransport: Send + Sync {
    /// This Mac's address on its private network.
    fn local_address(&self) -> Option<Ipv4Addr>;
    /// Whether the tunnel program is installed.
    fn tunnel_available(&self) -> bool;
    /// Starts a listener on exactly `address`.
    fn listen(
        &self,
        address: Ipv4Addr,
        offer: ShareOffer,
    ) -> PortFuture<'_, Result<ShareListener, String>>;
    /// Carries `origin` to a public address.
    fn open_tunnel(
        &self,
        origin: SocketAddr,
        cancel: StartCancel,
    ) -> PortFuture<'_, Result<Box<dyn RunningTunnel>, String>>;
}

/// How files reach this Mac (#636): its own network, and nothing else.
pub trait InboxTransport: Send + Sync {
    /// This Mac's address on its private network.
    fn local_address(&self) -> Option<Ipv4Addr>;
    /// Starts an inbox on exactly `address`.
    fn receive(
        &self,
        address: Ipv4Addr,
        token: ShareToken,
        folder: Arc<InboxFolder>,
        lifetime: Duration,
    ) -> PortFuture<'_, Result<InboxListener, String>>;
}

/// The person's own `cloudflared` and this Mac's network.
pub struct NativeShareTransport {
    environment: Arc<PlatformEnvironment>,
}

impl NativeShareTransport {
    pub fn new(environment: Arc<PlatformEnvironment>) -> Self {
        Self { environment }
    }

    fn cloudflared(&self) -> Option<PathBuf> {
        crate::tooling::resolve_with("cloudflared", &self.environment)
    }
}

#[cfg(unix)]
impl RunningTunnel for neati_platform::file_share::Tunnel {
    fn url(&self) -> String {
        neati_platform::file_share::Tunnel::url(self)
    }

    fn ended(&self) -> PortFuture<'static, ()> {
        Box::pin(neati_platform::file_share::Tunnel::ended(self))
    }

    fn stop(&mut self) {
        neati_platform::file_share::Tunnel::stop(self);
    }
}

const TUNNEL_MISSING: &str = "cloudflared is not installed on this Mac.";

impl ShareTransport for NativeShareTransport {
    fn local_address(&self) -> Option<Ipv4Addr> {
        neati_platform::file_share::private_address()
    }

    fn tunnel_available(&self) -> bool {
        cfg!(unix) && self.cloudflared().is_some()
    }

    fn listen(
        &self,
        address: Ipv4Addr,
        offer: ShareOffer,
    ) -> PortFuture<'_, Result<ShareListener, String>> {
        Box::pin(async move {
            ShareListener::start(address.into(), offer)
                .await
                .map_err(|_| "neati could not open a port for this share.".to_string())
        })
    }

    #[cfg(unix)]
    fn open_tunnel(
        &self,
        origin: SocketAddr,
        cancel: StartCancel,
    ) -> PortFuture<'_, Result<Box<dyn RunningTunnel>, String>> {
        /// Requesting an address and connecting to Cloudflare's edge.
        const CONNECT_WITHIN: std::time::Duration = std::time::Duration::from_secs(45);
        let program = self.cloudflared();
        Box::pin(async move {
            let program = program.ok_or_else(|| TUNNEL_MISSING.to_string())?;
            crate::blocking::run_blocking(
                move || {
                    neati_platform::file_share::Tunnel::open(
                        &program,
                        origin,
                        CONNECT_WITHIN,
                        &|| cancel.is_cancelled(),
                    )
                    .map(|tunnel| Box::new(tunnel) as Box<dyn RunningTunnel>)
                    .map_err(|error| error.message().to_string())
                },
                "file share tunnel",
            )
            .await
        })
    }

    #[cfg(not(unix))]
    fn open_tunnel(
        &self,
        _origin: SocketAddr,
        _cancel: StartCancel,
    ) -> PortFuture<'_, Result<Box<dyn RunningTunnel>, String>> {
        Box::pin(async { Err(TUNNEL_MISSING.to_string()) })
    }
}

impl InboxTransport for NativeShareTransport {
    fn local_address(&self) -> Option<Ipv4Addr> {
        neati_platform::file_share::private_address()
    }

    fn receive(
        &self,
        address: Ipv4Addr,
        token: ShareToken,
        folder: Arc<InboxFolder>,
        lifetime: Duration,
    ) -> PortFuture<'_, Result<InboxListener, String>> {
        Box::pin(async move {
            InboxListener::start(address.into(), token, folder, lifetime)
                .await
                .map_err(|_| "neati could not open a port to receive files.".to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Check again" has to work without a restart, so nothing about the
    /// search may be remembered. Compared with one folder this test owns: the
    /// machine running it may have its own `cloudflared` elsewhere.
    #[cfg(unix)]
    #[test]
    fn a_cloudflared_installed_while_neati_runs_is_found() {
        use neati_platform::PathFlavor;
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let environment =
            PlatformEnvironment::simulated(PathFlavor::current()).with_path_entry(folder.path());
        let transport = NativeShareTransport::new(Arc::new(environment));
        let program = folder.path().join("cloudflared");
        assert_ne!(transport.cloudflared().as_ref(), Some(&program));
        std::fs::write(&program, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(transport.cloudflared().as_ref(), Some(&program));
        assert!(transport.tunnel_available());
    }
}
