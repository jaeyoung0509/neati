//! What macOS says about the lid, the network, and who asks it to stay awake
//! (#640).
//!
//! Every answer is a query without a permission, a subprocess or a packet on
//! the network. `None` means the question has no answer here.

/// Whether the lid is closed; `None` on a machine without one.
pub fn lid_is_closed() -> Option<bool> {
    platform::lid_is_closed()
}

/// Whether this Mac has a way to the internet right now.
///
/// This is the routing table's answer: a network without internet behind it,
/// such as a hotel's sign-in page, still counts as a way.
pub fn has_internet_route() -> Option<bool> {
    platform::has_internet_route()
}

/// The programs that ask macOS not to sleep right now, by full path.
pub fn programs_holding_sleep() -> Vec<String> {
    platform::programs_holding_sleep()
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{c_char, c_int, c_long, c_void, CStr};
    use std::ptr;

    type CfRef = *const c_void;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOServiceMatching(name: *const c_char) -> CfRef;
        fn IOServiceGetMatchingService(main_port: u32, matching: CfRef) -> u32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: CfRef,
            allocator: CfRef,
            options: u32,
        ) -> CfRef;
        fn IOObjectRelease(object: u32) -> c_int;
        fn IOPMCopyAssertionsByProcess(assertions: *mut CfRef) -> c_int;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(allocator: CfRef, text: *const c_char, encoding: u32)
            -> CfRef;
        fn CFRelease(value: CfRef);
        fn CFGetTypeID(value: CfRef) -> usize;
        fn CFBooleanGetTypeID() -> usize;
        fn CFBooleanGetValue(value: CfRef) -> u8;
        fn CFNumberGetTypeID() -> usize;
        fn CFNumberGetValue(value: CfRef, kind: c_long, out: *mut c_void) -> u8;
        fn CFStringGetTypeID() -> usize;
        fn CFEqual(one: CfRef, other: CfRef) -> u8;
        fn CFArrayGetTypeID() -> usize;
        fn CFArrayGetCount(array: CfRef) -> c_long;
        fn CFArrayGetValueAtIndex(array: CfRef, index: c_long) -> CfRef;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFDictionaryGetCount(dictionary: CfRef) -> c_long;
        fn CFDictionaryGetKeysAndValues(dictionary: CfRef, keys: *mut CfRef, values: *mut CfRef);
        fn CFDictionaryGetValue(dictionary: CfRef, key: CfRef) -> CfRef;
    }

    #[link(name = "SystemConfiguration", kind = "framework")]
    extern "C" {
        fn SCNetworkReachabilityCreateWithAddress(
            allocator: CfRef,
            address: *const libc::sockaddr,
        ) -> CfRef;
        fn SCNetworkReachabilityGetFlags(target: CfRef, flags: *mut u32) -> u8;
    }

    const UTF8: u32 = 0x0800_0100;
    const SINT32: c_long = 3;
    const REACHABLE: u32 = 1 << 1;
    const CONNECTION_REQUIRED: u32 = 1 << 2;

    /// A Core Foundation object this module owns.
    struct Owned(CfRef);

    impl Owned {
        fn new(value: CfRef) -> Option<Self> {
            (!value.is_null()).then_some(Self(value))
        }

        fn text(text: &CStr) -> Option<Self> {
            // SAFETY: the text is NUL-ended and copied by the call.
            Self::new(unsafe { CFStringCreateWithCString(ptr::null(), text.as_ptr(), UTF8) })
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the value is not null and this is its one owner.
            unsafe { CFRelease(self.0) }
        }
    }

    pub fn lid_is_closed() -> Option<bool> {
        let key = Owned::text(c"AppleClamshellState")?;
        // SAFETY: the matching dictionary is consumed by the lookup, the
        // service is released once, and the property is read only after its
        // type was checked.
        unsafe {
            let service =
                IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr()));
            if service == 0 {
                return None;
            }
            let value = Owned::new(IORegistryEntryCreateCFProperty(
                service,
                key.0,
                ptr::null(),
                0,
            ));
            IOObjectRelease(service);
            let value = value?;
            (CFGetTypeID(value.0) == CFBooleanGetTypeID()).then(|| CFBooleanGetValue(value.0) != 0)
        }
    }

    pub fn has_internet_route() -> Option<bool> {
        // SAFETY: an all-zero IPv4 address is the documented question "is
        // there a default route"; it is valid for the whole call.
        unsafe {
            let mut address: libc::sockaddr_in = std::mem::zeroed();
            address.sin_len = std::mem::size_of::<libc::sockaddr_in>() as u8;
            address.sin_family = libc::AF_INET as libc::sa_family_t;
            let target = Owned::new(SCNetworkReachabilityCreateWithAddress(
                ptr::null(),
                (&raw const address).cast(),
            ))?;
            let mut flags = 0;
            (SCNetworkReachabilityGetFlags(target.0, &mut flags) != 0)
                .then_some(flags & REACHABLE != 0 && flags & CONNECTION_REQUIRED == 0)
        }
    }

    pub fn programs_holding_sleep() -> Vec<String> {
        sleep_holders().into_iter().filter_map(program_of).collect()
    }

    fn sleep_holders() -> Vec<c_int> {
        let Some(kind_key) = Owned::text(c"AssertType") else {
            return Vec::new();
        };
        let kinds: Vec<Owned> = [
            c"PreventUserIdleSystemSleep",
            c"NoIdleSleepAssertion",
            c"PreventSystemSleep",
        ]
        .into_iter()
        .filter_map(Owned::text)
        .collect();
        // SAFETY: the dictionary is owned by this function; every value read
        // out of it is borrowed from it and its type is checked first. Both
        // arrays hold as many places as the dictionary has entries.
        unsafe {
            let mut assertions: CfRef = ptr::null();
            if IOPMCopyAssertionsByProcess(&mut assertions) != 0 {
                return Vec::new();
            }
            let Some(assertions) = Owned::new(assertions) else {
                return Vec::new();
            };
            if CFGetTypeID(assertions.0) != CFDictionaryGetTypeID() {
                return Vec::new();
            }
            let count = CFDictionaryGetCount(assertions.0).max(0) as usize;
            let mut pids = vec![ptr::null(); count];
            let mut lists = vec![ptr::null(); count];
            CFDictionaryGetKeysAndValues(assertions.0, pids.as_mut_ptr(), lists.as_mut_ptr());
            pids.into_iter()
                .zip(lists)
                .filter(|(_, list)| holds(*list, kind_key.0, &kinds))
                .filter_map(|(pid, _)| number(pid))
                .collect()
        }
    }

    /// Whether one process's list names a kind that stops the Mac sleeping.
    unsafe fn holds(list: CfRef, kind_key: CfRef, kinds: &[Owned]) -> bool {
        if list.is_null() || CFGetTypeID(list) != CFArrayGetTypeID() {
            return false;
        }
        (0..CFArrayGetCount(list)).any(|index| {
            let assertion = CFArrayGetValueAtIndex(list, index);
            if assertion.is_null() || CFGetTypeID(assertion) != CFDictionaryGetTypeID() {
                return false;
            }
            let kind = CFDictionaryGetValue(assertion, kind_key);
            !kind.is_null()
                && CFGetTypeID(kind) == CFStringGetTypeID()
                && kinds.iter().any(|known| CFEqual(kind, known.0) != 0)
        })
    }

    unsafe fn number(value: CfRef) -> Option<c_int> {
        if value.is_null() || CFGetTypeID(value) != CFNumberGetTypeID() {
            return None;
        }
        let mut number: c_int = 0;
        (CFNumberGetValue(value, SINT32, (&raw mut number).cast()) != 0).then_some(number)
    }

    fn program_of(pid: c_int) -> Option<String> {
        let mut path = [0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: the buffer is as long as the call is told.
        let length =
            unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
        let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
        std::str::from_utf8(path.get(..length)?)
            .ok()
            .map(str::to_owned)
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    pub fn lid_is_closed() -> Option<bool> {
        None
    }

    pub fn has_internet_route() -> Option<bool> {
        None
    }

    pub fn programs_holding_sleep() -> Vec<String> {
        Vec::new()
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::process::Command;

    /// `caffeinate` is part of macOS and ends by itself.
    #[test]
    fn a_program_that_asks_to_stay_awake_is_named() {
        let mut asking = Command::new("/usr/bin/caffeinate")
            .args(["-i", "-t", "20"])
            .spawn()
            .unwrap();
        let named = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            programs_holding_sleep().contains(&"/usr/bin/caffeinate".to_owned())
        });
        asking.kill().unwrap();
        asking.wait().unwrap();
        assert!(named);
    }

    #[test]
    fn the_network_question_has_an_answer() {
        assert!(has_internet_route().is_some());
    }
}
