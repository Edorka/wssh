use ssh2::{Channel, ErrorCode, KeyboardInteractivePrompt, Prompt, Session};
use std::io::Read;
use std::marker::{Send, Sync};
use std::net::TcpStream; // In order to use Channel::read_to_string()
use std::thread;
use log::error;

#[derive(Debug)]
pub struct RunOutput(pub String, pub i32);

pub enum RunResult {
    Ok(RunOutput),
    Err(RunOutput),
}

pub trait ShellProvider: Send + Sync {
    fn connect(&self, host: &str, user: &str, password: &str) -> Result<Session, RunOutput>;
    fn run_command(&self, shell: &Session, command: &str) -> RunResult;
}

#[derive(Debug)]
pub struct SSHClient;

impl SSHClient {
    pub fn new() -> SSHClient {
        SSHClient {}
    }
}

unsafe impl Send for SSHClient {}
unsafe impl Sync for SSHClient {}

impl ShellProvider for SSHClient {
    fn connect(&self, host: &str, username: &str, password: &str) -> Result<Session, RunOutput> {
        let tcp = match TcpStream::connect(host.to_string()) {
            Ok(tcp) => tcp,
            Err(e) => return Err(RunOutput(format!("Failed to connect to {}: {}", host, e), -1)),
        };
        
        let mut sess = match Session::new() {
            Ok(sess) => sess,
            Err(e) => return Err(RunOutput(format!("Failed to create SSH session: {}", e), -2)),
        };
        
        sess.set_tcp_stream(tcp);
        
        if let Err(e) = sess.handshake() {
            return Err(RunOutput(format!("SSH handshake failed: {}", e), -3));
        }
        
        struct Prompter {
            password: String,
        }

        impl KeyboardInteractivePrompt for Prompter {
            fn prompt<'a>(
                &mut self,
                _username: &str,
                _instructions: &str,
                prompts: &[Prompt<'a>],
            ) -> Vec<String> {
                prompts.iter().map(|_| self.password.to_owned()).collect()
            }
        }

        let mut prompt = Prompter {
            password: password.to_string(),
        };
        match sess.userauth_keyboard_interactive(username, &mut prompt) {
            Ok(_) => Ok(sess),
            Err(ssh_error) => {
                let msg = ssh_error.message();
                match ssh_error.code() {
                    ErrorCode::Session(code_number) => Err(RunOutput(msg.to_string(), code_number)),
                    _ => Err(RunOutput(msg.to_string(), -255)),
                }
            }
        }
    }

    fn run_command(&self, shell: &Session, command: &str) -> RunResult {
        let mut channel: Channel = match shell.channel_session() {
            Ok(channel) => channel,
            Err(e) => {
                error!("Failed to create channel: {}", e);
                return RunResult::Err(RunOutput(format!("Failed to create channel: {}", e), -4));
            }
        };
        
        if let Err(e) = channel.exec(command) {
            error!("Failed to execute command '{}': {}", command, e);
            return RunResult::Err(RunOutput(format!("Failed to execute command '{}': {}", command, e), -5));
        }

        // unread stderr above the channel window (~2MiB) blocks the process
        // remotely and hangs stdout reading; discard it concurrently and
        // byte-for-byte (no decoding, no buffering in memory).
        let mut stderr_stream = channel.stderr();
        let stderr_thread = thread::spawn(move || {
            let _ = std::io::copy(&mut stderr_stream, &mut std::io::sink());
        });

        let mut s = String::new();
        let stdout_result = channel.read_to_string(&mut s);

        // join first so even the stdout error path does not leak the reader
        if stderr_thread.join().is_err() {
            error!("stderr reader panicked");
            return RunResult::Err(RunOutput("Failed to read command stderr".to_string(), -8));
        }

        if let Err(e) = stdout_result {
            error!("Failed to read command output: {}", e);
            return RunResult::Err(RunOutput(format!("Failed to read command output: {}", e), -6));
        }

        if let Err(e) = channel.wait_close() {
            error!("Failed to close channel: {}", e);
            return RunResult::Err(RunOutput(format!("Failed to close channel: {}", e), -7));
        }
        
        match channel.exit_status() {
            Ok(code) => RunResult::Ok(RunOutput(s, code)),
            Err(ssh_error) => {
                let msg = ssh_error.message();
                match ssh_error.code() {
                    ErrorCode::Session(code_number) => {
                        RunResult::Err(RunOutput(msg.to_string(), code_number))
                    }
                    _ => RunResult::Err(RunOutput(msg.to_string(), -1)),
                }
            }
        }
    }
}
