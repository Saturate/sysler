use std::{error::Error, fmt, io, net::SocketAddr, sync::Arc, time::Duration};

use reqwest::{
    Certificate, Client, ClientBuilder,
    dns::{Addrs, Name, Resolve, Resolving},
    redirect::Policy,
};
use tokio::net::lookup_host;

use crate::public_address::is_public;

const TIME_LIMIT: Duration = Duration::from_secs(30);

pub struct OutsideSettings {
    pub names: Arc<dyn Resolve>,
    pub also_allowed: Option<SocketAddr>,
    pub only_certificate: Option<Certificate>,
    pub time_limit: Duration,
}

struct SystemNames;

struct PublicOnly {
    names: Arc<dyn Resolve>,
    also_allowed: Option<SocketAddr>,
}

#[derive(Debug)]
pub(crate) struct NoPublicAddress;

impl Default for OutsideSettings {
    fn default() -> Self {
        Self {
            names: Arc::new(SystemNames),
            also_allowed: None,
            only_certificate: None,
            time_limit: TIME_LIMIT,
        }
    }
}

impl OutsideSettings {
    pub(crate) fn client(self) -> ClientBuilder {
        let names = PublicOnly {
            names: self.names,
            also_allowed: self.also_allowed,
        };
        let builder = Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(Policy::none())
            .pool_max_idle_per_host(0)
            .dns_resolver(Arc::new(names));
        match self.only_certificate {
            Some(certificate) => builder.tls_certs_only([certificate]),
            None => builder,
        }
    }
}

impl Resolve for SystemNames {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Addrs = Box::new(
                lookup_host((name.as_str(), 0))
                    .await?
                    .collect::<Vec<_>>()
                    .into_iter(),
            );
            Ok(found)
        })
    }
}

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        let (found, also_allowed) = (self.names.resolve(name), self.also_allowed);
        Box::pin(async move {
            let found: Vec<SocketAddr> = found.await?.collect();
            if found.is_empty() {
                return Err(io::Error::from(io::ErrorKind::NotFound).into());
            }
            let public: Vec<SocketAddr> = found
                .into_iter()
                .filter(|address| is_public(address.ip()) || Some(*address) == also_allowed)
                .collect();
            if public.is_empty() {
                return Err(NoPublicAddress.into());
            }
            let public: Addrs = Box::new(public.into_iter());
            Ok(public)
        })
    }
}

impl fmt::Display for NoPublicAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the name has no public address")
    }
}

impl Error for NoPublicAddress {}
