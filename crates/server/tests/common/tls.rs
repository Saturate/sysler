use std::{
    collections::BTreeMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::Router;
use reqwest::{
    Certificate,
    dns::{Addrs, Name, Resolve, Resolving},
};
use server::OutsideSettings;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        crypto::aws_lc_rs,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer, pem::PemObject},
    },
};

use super::issuer::ED25519_PKCS8_PREFIX;

const CERTIFICATE: &[u8] = include_bytes!("outside.pem");

#[derive(Clone)]
pub struct Outside {
    pub address: SocketAddr,
    names: Arc<Mutex<BTreeMap<String, Vec<SocketAddr>>>>,
}

impl Outside {
    pub async fn serve(app: Router) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let plain = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let behind = plain.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(plain, app).await });
        let tls = acceptor();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(pass_on(tls.clone(), stream, behind));
            }
        });
        Self {
            address,
            names: Arc::default(),
        }
    }

    pub fn name(&self, name: &str, address: SocketAddr) {
        let mut names = self.names.lock().unwrap();
        names.entry(name.to_owned()).or_default().push(address);
    }

    pub fn settings(&self) -> OutsideSettings {
        OutsideSettings {
            names: Arc::new(self.clone()),
            also_allowed: Some(self.address),
            only_certificate: Some(Certificate::from_pem(CERTIFICATE).unwrap()),
            time_limit: Duration::from_secs(2),
        }
    }
}

impl Resolve for Outside {
    fn resolve(&self, name: Name) -> Resolving {
        let found = self.names.lock().unwrap().get(name.as_str()).cloned();
        Box::pin(async move {
            let addresses: Addrs = Box::new(found.ok_or("no such name")?.into_iter());
            Ok(addresses)
        })
    }
}

fn acceptor() -> TlsAcceptor {
    let key = [ED25519_PKCS8_PREFIX.as_slice(), &[7; 32]].concat();
    let certificate = CertificateDer::from_pem_slice(CERTIFICATE).unwrap();
    let provider = Arc::new(aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], PrivatePkcs8KeyDer::from(key).into())
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

async fn pass_on(tls: TlsAcceptor, stream: TcpStream, to: SocketAddr) {
    let Ok(outside) = tls.accept(stream).await else {
        return;
    };
    let inside = TcpStream::connect(to).await.unwrap();
    let (mut from_client, mut to_client) = tokio::io::split(outside);
    let (mut from_app, mut to_app) = inside.into_split();
    tokio::spawn(async move {
        let mut buffer = [0; 8192];
        while let Ok(read @ 1..) = from_client.read(&mut buffer).await {
            if to_app.write_all(&buffer[..read]).await.is_err() {
                break;
            }
        }
    });
    let _ = tokio::io::copy(&mut from_app, &mut to_client).await;
    let _ = to_client.shutdown().await;
}
