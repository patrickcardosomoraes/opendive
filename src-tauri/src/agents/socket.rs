//! The door itself: a Unix socket in a folder that only the owner can open. Nothing on the network.

use super::wire::{Outcome, Reply, Request, Why, LONGEST_LINE, SOCKET};
use super::{Agents, House};
use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Semaphore;

/// A program that connects and says nothing does not hold a place for long.
const SPEAK_UP: Duration = Duration::from_secs(5);
const MOST_AT_ONCE: usize = 16;

pub fn private_folder(folder: &Path) -> io::Result<()> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700))
}

/// Takes the place of a socket left behind, but never that of another OpenDive that is open.
pub async fn listen(folder: &Path) -> io::Result<UnixListener> {
    private_folder(folder)?;
    let path = folder.join(SOCKET);
    if UnixStream::connect(&path).await.is_ok() {
        return Err(io::Error::new(io::ErrorKind::AddrInUse, "outro OpenDive já está aberto"));
    }
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

pub async fn open_door(listener: UnixListener, folder: &Path, agents: Arc<Agents>, house: Arc<dyn House>) -> io::Result<()> {
    let owner = fs::metadata(folder)?.uid();
    let places = Arc::new(Semaphore::new(MOST_AT_ONCE));
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        // The folder already keeps other users out. This does not depend on it.
        if stream.peer_cred().map(|who| who.uid()).ok() != Some(owner) {
            continue;
        }
        let Ok(place) = places.clone().try_acquire_owned() else { continue };
        let (agents, house) = (agents.clone(), house.clone());
        tokio::spawn(async move {
            let _ = attend(stream, &agents, house.as_ref()).await;
            drop(place);
        });
    }
}

async fn attend(stream: UnixStream, agents: &Agents, house: &dyn House) -> io::Result<()> {
    let (read, mut write) = stream.into_split();
    let mut line = String::new();
    let mut read = BufReader::new(read.take(LONGEST_LINE));
    let spoke = tokio::time::timeout(SPEAK_UP, read.read_line(&mut line)).await;
    let request = match spoke {
        Ok(Ok(_)) if line.ends_with('\n') => serde_json::from_str::<Request>(&line).ok(),
        Ok(Ok(0)) | Err(_) => return Ok(()),
        _ => None,
    };
    let reply = match request {
        Some(request) => {
            // Gone before the answer, as when the person gives up on the tool: nobody is waiting here.
            let mut rest = [0u8; 1];
            tokio::select! {
                reply = agents.serve(house, request) => reply,
                _ = read.read(&mut rest) => return Ok(()),
            }
        }
        None => Reply {
            new_key: None,
            outcome: Outcome::No { why: Why::Invalid, message: "Pedido que o OpenDive não entende.".into() },
        },
    };
    let mut answer = serde_json::to_vec(&reply)?;
    answer.push(b'\n');
    write.write_all(&answer).await
}
