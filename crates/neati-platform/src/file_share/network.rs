//! This Mac's address on its private network.

use std::net::Ipv4Addr;

/// The private IPv4 address of the first active Ethernet or Wi-Fi interface.
///
/// A share binds to this one address and never to every interface. An address
/// that is reachable from the internet, a VPN or a virtual machine bridge is
/// not "this network", so those are left out; with nothing left the answer is
/// `None` and the local choice is not offered.
#[cfg(target_os = "macos")]
pub fn private_address() -> Option<Ipv4Addr> {
    let mut found: Vec<(String, Ipv4Addr)> = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` fills `list` on success; each entry is read only
    // while the list is alive, and the list is freed once below.
    unsafe {
        if libc::getifaddrs(&mut list) != 0 {
            return None;
        }
        let mut cursor = list;
        while let Some(entry) = cursor.as_ref() {
            cursor = entry.ifa_next;
            let Some(address) = entry.ifa_addr.as_ref() else {
                continue;
            };
            if i32::from(address.sa_family) != libc::AF_INET {
                continue;
            }
            let flags = entry.ifa_flags as i32;
            let active = libc::IFF_UP | libc::IFF_RUNNING;
            if flags & active != active || flags & (libc::IFF_LOOPBACK | libc::IFF_POINTOPOINT) != 0
            {
                continue;
            }
            let address = &*(entry.ifa_addr as *const libc::sockaddr_in);
            let name = std::ffi::CStr::from_ptr(entry.ifa_name)
                .to_string_lossy()
                .into_owned();
            found.push((name, Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr))));
        }
        libc::freeifaddrs(list);
    }
    choose(found)
}

#[cfg(not(target_os = "macos"))]
pub fn private_address() -> Option<Ipv4Addr> {
    None
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn choose(mut interfaces: Vec<(String, Ipv4Addr)>) -> Option<Ipv4Addr> {
    let number = |name: &str| {
        name.strip_prefix("en")
            .and_then(|rest| rest.parse::<u32>().ok())
    };
    interfaces.retain(|(name, address)| number(name).is_some() && address.is_private());
    interfaces.sort_by_key(|(name, address)| (number(name), *address));
    interfaces.first().map(|(_, address)| *address)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str, address: [u8; 4]) -> (String, Ipv4Addr) {
        (name.to_string(), Ipv4Addr::from(address))
    }

    #[test]
    fn only_a_private_address_of_a_real_network_is_offered() {
        assert_eq!(
            choose(vec![
                at("utun3", [10, 8, 0, 2]),
                at("bridge100", [192, 168, 64, 1]),
                at("en10", [192, 168, 1, 9]),
                at("en0", [192, 168, 1, 5]),
            ]),
            Some(Ipv4Addr::new(192, 168, 1, 5))
        );
        // A public address would put the "local" share on the internet.
        assert_eq!(choose(vec![at("en0", [203, 0, 113, 7])]), None);
        assert_eq!(choose(vec![at("en0", [169, 254, 3, 4])]), None);
        assert_eq!(choose(vec![at("lo0", [127, 0, 0, 1])]), None);
        assert_eq!(choose(Vec::new()), None);
    }
}
