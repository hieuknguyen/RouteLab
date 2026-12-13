use crate::model::{Protocol, Proxy};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    io::{self, ErrorKind},
    net::IpAddr,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

pub fn invalid(msg: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, msg)
}
pub fn address(host: &str, port: u16) -> io::Result<Vec<u8>> {
    let mut a = Vec::new();
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            a.push(1);
            a.extend(ip.octets());
        }
        Ok(IpAddr::V6(ip)) => {
            a.push(4);
            a.extend(ip.octets());
        }
        Err(_) => {
            if host.is_empty()
                || host.len() > 255
                || host
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace() || "/\\@?#[]:".contains(c))
            {
                return Err(invalid("Invalid destination"));
            }
            a.extend([3, host.len() as u8]);
            a.extend(host.as_bytes());
        }
    }
    a.extend(port.to_be_bytes());
    Ok(a)
}
pub async fn read_address(s: &mut TcpStream, kind: u8) -> io::Result<(String, u16)> {
    let host = match kind {
        1 => {
            let mut b = [0; 4];
            s.read_exact(&mut b).await?;
            std::net::Ipv4Addr::from(b).to_string()
        }
        4 => {
            let mut b = [0; 16];
            s.read_exact(&mut b).await?;
            std::net::Ipv6Addr::from(b).to_string()
        }
        3 => {
            let n = s.read_u8().await? as usize;
            let mut b = vec![0; n];
            s.read_exact(&mut b).await?;
            String::from_utf8(b).map_err(|_| invalid("Invalid host"))?
        }
        _ => return Err(invalid("Invalid SOCKS address")),
    };
    let port = s.read_u16().await?;
    Ok((host, port))
}
pub async fn connect(p: &Proxy, host: &str, port: u16) -> io::Result<TcpStream> {
    p.validate().map_err(|e| invalid(&e))?;
    p.require_secret().map_err(|e| invalid(&e))?;
    let a = address(host, port)?;
    if port == 0 {
        return Err(invalid("Invalid port"));
    }
    let mut s = TcpStream::connect((p.host.as_str(), p.port)).await?;
    match p.protocol {
        Protocol::Socks5 => {
            let method = if p.username.is_empty() { 0 } else { 2 };
            s.write_all(&[5, 1, method]).await?;
            let mut r = [0; 2];
            s.read_exact(&mut r).await?;
            if r != [5, method] {
                return Err(invalid("SOCKS5 authentication method rejected"));
            }
            if method == 2 {
                let mut auth = vec![1, p.username.len() as u8];
                auth.extend(p.username.as_bytes());
                auth.push(p.password.len() as u8);
                auth.extend(p.password.as_bytes());
                s.write_all(&auth).await?;
                s.read_exact(&mut r).await?;
                if r != [1, 0] {
                    return Err(invalid("SOCKS5 authentication failed"));
                }
            }
            let mut req = vec![5, 1, 0];
            req.extend(a);
            s.write_all(&req).await?;
            let mut h = [0; 4];
            s.read_exact(&mut h).await?;
            if h[0] != 5 || h[1] != 0 || h[2] != 0 {
                return Err(invalid("SOCKS5 CONNECT rejected"));
            }
            read_address(&mut s, h[3]).await?;
        }
        Protocol::HttpConnect => {
            let authority = if host.contains(':') {
                format!("[{host}]:{port}")
            } else {
                format!("{host}:{port}")
            };
            let mut req = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n");
            if !p.username.is_empty() {
                req.push_str(&format!(
                    "Proxy-Authorization: Basic {}\r\n",
                    STANDARD.encode(format!("{}:{}", p.username, p.password))
                ));
            }
            req.push_str("\r\n");
            s.write_all(req.as_bytes()).await?;
            let mut header = Vec::new();
            while !header.ends_with(b"\r\n\r\n") {
                if header.len() >= 16384 {
                    return Err(invalid("Proxy header too large"));
                }
                header.push(s.read_u8().await?);
            }
            let line = std::str::from_utf8(&header)
                .map_err(|_| invalid("Invalid HTTP response"))?
                .lines()
                .next()
                .unwrap_or("");
            let mut words = line.split_whitespace();
            if !words.next().unwrap_or("").starts_with("HTTP/")
                || !matches!(
                    words.next().and_then(|x| x.parse::<u16>().ok()),
                    Some(200..=299)
                )
            {
                return Err(invalid("HTTP CONNECT rejected"));
            }
        }
    }
    Ok(s)
}
