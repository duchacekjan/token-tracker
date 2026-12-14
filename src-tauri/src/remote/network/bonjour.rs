//! Register the IPv4 host record directly with macOS mDNSResponder.
//! A DNS-SD service instance alone does not guarantee Safari can resolve its host.
use std::{
    ffi::{c_char, c_void, CString},
    net::Ipv4Addr,
    ptr,
    time::Duration,
};

type Ref = *mut c_void;
type Reply = extern "C" fn(Ref, Ref, u32, i32, Ref);

// Apple SDK dns_sd.h, provided by libSystem.
extern "C" {
    fn DNSServiceCreateConnection(service: *mut Ref) -> i32;
    fn DNSServiceRegisterRecord(
        service: Ref,
        record: *mut Ref,
        flags: u32,
        index: u32,
        name: *const c_char,
        kind: u16,
        class: u16,
        len: u16,
        data: *const c_void,
        ttl: u32,
        callback: Reply,
        context: Ref,
    ) -> i32;
    fn DNSServiceRefSockFD(service: Ref) -> i32;
    fn DNSServiceProcessResult(service: Ref) -> i32;
    fn DNSServiceRefDeallocate(service: Ref);
}

pub struct Advertisement {
    service: Ref,
    result: Box<Option<i32>>,
}

// SAFETY: the connection is exclusively owned. Only check() processes
// callbacks, synchronously, and there is no dispatch queue or run loop.
unsafe impl Send for Advertisement {}

extern "C" fn registered(_: Ref, _: Ref, _: u32, error: i32, context: Ref) {
    // SAFETY: the boxed result stays allocated until the service is deallocated.
    unsafe { *context.cast::<Option<i32>>() = Some(error) };
}

fn success(code: i32) -> anyhow::Result<()> {
    match code {
        0 => Ok(()),
        -65548 => anyhow::bail!("Local name already in use. Choose another hostname."),
        _ => anyhow::bail!("Bonjour registration failed ({code}). Check local network access."),
    }
}

impl Advertisement {
    pub async fn publish(name: &str, ip: Ipv4Addr, index: u32) -> anyhow::Result<Self> {
        anyhow::ensure!(index != 0, "Select a specific network interface");
        let name = CString::new(format!("{name}."))?;
        let mut ad = Self {
            service: ptr::null_mut(),
            result: Box::new(None),
        };
        const UNIQUE: u32 = 0x20;
        const A: u16 = 1;
        const IN: u16 = 1;
        // SAFETY: DNSServiceRegisterRecord copies the name and four network-order
        // bytes. The callback context remains at its stable allocation.
        unsafe {
            let mut record = ptr::null_mut();
            success(DNSServiceCreateConnection(&mut ad.service))?;
            success(DNSServiceRegisterRecord(
                ad.service,
                &mut record,
                UNIQUE,
                index,
                name.as_ptr(),
                A,
                IN,
                4,
                ip.octets().as_ptr().cast(),
                0,
                registered,
                ptr::from_mut(ad.result.as_mut()).cast(),
            ))?;
        }
        tokio::time::timeout(Duration::from_secs(5), async {
            while !ad.check()? {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Ok::<_, anyhow::Error>(())
        })
        .await
        .map_err(|_| {
            anyhow::anyhow!("Bonjour did not confirm the hostname. Check local network access.")
        })??;
        Ok(ad)
    }

    pub fn check(&mut self) -> anyhow::Result<bool> {
        // SAFETY: the connection owns the descriptor. Process only ready replies.
        unsafe {
            let mut fd = libc::pollfd {
                fd: DNSServiceRefSockFD(self.service),
                events: libc::POLLIN,
                revents: 0,
            };
            anyhow::ensure!(fd.fd >= 0, "Bonjour disconnected");
            match libc::poll(&mut fd, 1, 0) {
                -1 => return Err(std::io::Error::last_os_error().into()),
                0 => (),
                _ => success(DNSServiceProcessResult(self.service))?,
            }
        }
        if let Some(code) = *self.result {
            success(code)?;
        }
        Ok(self.result.is_some())
    }
}

impl Drop for Advertisement {
    fn drop(&mut self) {
        if !self.service.is_null() {
            // SAFETY: sole owner, also releases the associated A record.
            unsafe { DNSServiceRefDeallocate(self.service) };
        }
    }
}
