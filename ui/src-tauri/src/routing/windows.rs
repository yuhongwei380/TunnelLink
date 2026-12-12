use ipnet::IpNet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use windows_sys::Win32::{NetworkManagement::IpHelper::*, Networking::WinSock::*};

fn address(ip: IpAddr) -> SOCKADDR_INET {
    match ip {
        IpAddr::V4(v) => SOCKADDR_INET {
            Ipv4: SOCKADDR_IN {
                sin_family: AF_INET,
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(v.octets()),
                    },
                },
                ..Default::default()
            },
        },
        IpAddr::V6(v) => SOCKADDR_INET {
            Ipv6: SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                sin6_addr: IN6_ADDR {
                    u: IN6_ADDR_0 { Byte: v.octets() },
                },
                ..Default::default()
            },
        },
    }
}
fn best(ip: IpAddr) -> Option<Path> {
    // Only extract the fields we use. Native BOOLEAN bytes in an IP Helper
    // output buffer need not be valid Rust bool discriminants.
    let mut row = std::mem::MaybeUninit::<MIB_IPFORWARD_ROW2>::zeroed();
    let mut src = SOCKADDR_INET::default();
    // GetBestRoute2 writes both outputs and uses the destination family.
    unsafe {
        if GetBestRoute2(
            std::ptr::null(),
            0,
            std::ptr::null(),
            &address(ip),
            0,
            row.as_mut_ptr(),
            &mut src,
        ) != 0
        {
            return None;
        }
        let ptr = row.as_ptr();
        Some(Path {
            index: (*ptr).InterfaceIndex,
            hop: (*ptr).NextHop,
        })
    }
}
#[derive(Clone, Copy)]
pub struct Path {
    index: u32,
    hop: SOCKADDR_INET,
}
impl Path {
    pub fn local(v6: bool) -> Option<Self> {
        // Lookup only, no packet is sent.
        best(
            if v6 {
                "2001:4860:4860::8888"
            } else {
                "1.1.1.1"
            }
            .parse()
            .ok()?,
        )
    }
    pub fn vpn(ip: IpAddr, gw: Option<IpAddr>) -> Option<Self> {
        // Routing to our own address may select loopback. Find the actual
        // adapter that owns the tunnel address, rejecting ambiguous matches.
        let mut table = std::ptr::null_mut();
        let family = if ip.is_ipv4() { AF_INET } else { AF_INET6 };
        let mut index = None;
        unsafe {
            if GetUnicastIpAddressTable(family, &mut table) != 0 || table.is_null() {
                return None;
            }
            // The OS returns NumEntries rows in the variable-length Table.
            let rows = std::ptr::addr_of!((*table).Table).cast::<MIB_UNICASTIPADDRESS_ROW>();
            for i in 0..(*table).NumEntries as usize {
                let row = rows.add(i);
                let addr = (*row).Address;
                let assigned = match addr.si_family {
                    AF_INET => {
                        IpAddr::V4(Ipv4Addr::from(addr.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes()))
                    }
                    AF_INET6 => IpAddr::V6(Ipv6Addr::from(addr.Ipv6.sin6_addr.u.Byte)),
                    _ => continue,
                };
                // An address can be present but unusable during Windows DAD.
                if (*row).DadState != IpDadStatePreferred && (*row).DadState != IpDadStateDeprecated
                {
                    continue;
                }
                if assigned == ip && index.replace((*row).InterfaceIndex).is_some() {
                    index = None;
                    break;
                }
            }
            FreeMibTable(table.cast());
        }
        Some(Self {
            index: index?,
            hop: address(gw.unwrap_or_else(|| {
                if ip.is_ipv4() {
                    Ipv4Addr::UNSPECIFIED.into()
                } else {
                    Ipv6Addr::UNSPECIFIED.into()
                }
            })),
        })
    }
    pub fn same(&self, other: &Self) -> bool {
        self.index == other.index
    }
    pub fn dns(&self) -> Result<Vec<IpAddr>, String> {
        let system = std::env::var_os("SystemRoot").ok_or("Missing Windows system directory")?;
        let shell = std::path::PathBuf::from(system)
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let query = format!(
            "(Get-DnsClientServerAddress -InterfaceIndex {} -ErrorAction Stop).ServerAddresses",
            self.index
        );
        let result = crate::worker::command(shell)
            .args(["-NoProfile", "-NonInteractive", "-Command", &query])
            .output()
            .map_err(|e| e.to_string())?;
        if !result.status.success() {
            return Err("Cannot read local DNS servers".into());
        }
        Ok(String::from_utf8_lossy(&result.stdout)
            .lines()
            .filter_map(|l| l.trim().parse().ok())
            .collect())
    }
    pub fn diagnostic(&self, ip: IpAddr) -> String {
        let actual = best(ip)
            .map(|p| p.index.to_string())
            .unwrap_or_else(|| "—".into());
        format!(
            "{} · {} → {}",
            if ip.is_ipv4() { "IPv4" } else { "IPv6" },
            actual,
            self.index
        )
    }
    pub fn active(&self, ip: IpAddr) -> bool {
        best(ip).is_some_and(|path| self.same(&path))
    }
    fn entry(&self, net: IpNet) -> MIB_IPFORWARD_ROW2 {
        // InitializeIpForwardEntry fills all four BOOLEAN fields with 0xff.
        // windows-sys models these fields as bool. Construct valid values from
        // the outset, including when Rust uses their niches in Result/Option.
        MIB_IPFORWARD_ROW2 {
            InterfaceIndex: self.index,
            DestinationPrefix: IP_ADDRESS_PREFIX {
                Prefix: address(net.network()),
                PrefixLength: net.prefix_len(),
            },
            NextHop: self.hop,
            SitePrefixLength: u8::MAX,
            ValidLifetime: 300,
            PreferredLifetime: 300,
            Metric: 1,
            Protocol: MIB_IPPROTO_NETMGMT,
            Loopback: false,
            AutoconfigureAddress: false,
            Publish: false,
            Immortal: false,
            ..Default::default()
        }
    }
    pub fn add(&self, net: IpNet) -> Result<Option<Route>, String> {
        let row = self.entry(net);
        // Never replace or delete routes which predated this session.
        match unsafe { CreateIpForwardEntry2(&row) } {
            0 => Ok(Some(Route(row))),
            5010 | 183 if self.active(net.network()) => Ok(None),
            code => Err(format!("Cannot install {net}: Windows error {code}")),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_rows_have_canonical_flags_and_preserve_dns_destination() {
        // No Create/Set/DeleteIpForwardEntry calls in this test.
        let path = Path {
            index: 16,
            hop: address("10.21.0.1".parse().unwrap()),
        };
        let ip: IpAddr = "192.168.7.2".parse().unwrap();
        // Exercise the same nested enum layout as add() without owning
        // or removing an OS route. Check the bytes, not optimized bool reads.
        let candidate: Result<Option<std::mem::ManuallyDrop<Route>>, String> = Ok(Some(
            std::mem::ManuallyDrop::new(Route(path.entry(ip.into()))),
        ));
        let route = std::hint::black_box(candidate).unwrap().unwrap();
        let row = &route.0;
        for flag in [
            &row.Loopback,
            &row.AutoconfigureAddress,
            &row.Publish,
            &row.Immortal,
        ] {
            assert_eq!(
                unsafe { std::ptr::from_ref(flag).cast::<u8>().read_volatile() },
                0
            );
        }
        assert_eq!(row.InterfaceIndex, 16);
        assert_eq!(row.DestinationPrefix.PrefixLength, 32);
        assert_eq!(
            unsafe {
                row.DestinationPrefix
                    .Prefix
                    .Ipv4
                    .sin_addr
                    .S_un
                    .S_addr
                    .to_ne_bytes()
            },
            [192, 168, 7, 2]
        );
        assert_eq!((row.PreferredLifetime, row.ValidLifetime), (300, 300));
        for net in &crate::routing::CHINA.db.networks {
            let row = path.entry(*net);
            assert_eq!(row.DestinationPrefix.PrefixLength, net.prefix_len());
            assert!(!row.Loopback && !row.AutoconfigureAddress && !row.Publish && !row.Immortal);
        }
    }
}

pub struct Route(MIB_IPFORWARD_ROW2);
impl Route {
    pub fn renew(&self) -> Result<(), String> {
        let result = unsafe { SetIpForwardEntry2(&self.0) };
        if result != 0 {
            return Err(format!(
                "Route disappeared during the session (Windows error {result})"
            ));
        }
        Ok(())
    }
}
impl Drop for Route {
    fn drop(&mut self) {
        unsafe {
            DeleteIpForwardEntry2(&self.0);
        }
    }
}
