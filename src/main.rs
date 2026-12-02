mod admin;
mod bridge;
mod config;
mod net;
mod support;
mod wb;

use std::sync::Arc;

use clap::{Parser, Subcommand};

use crate::admin::keys::Ledger;
use crate::bridge::rotator::Rotation;
use crate::bridge::server::BridgeState;
use crate::support::consts::{KEYS_FILE, PROXY_FILE};
use crate::support::log::{arm, lg, lr, ly};
use crate::wb::cookies::Account;

#[derive(Parser)]
#[command(name = "workbuddybridge", version, about = "OpenAI compatible bridge for WorkBuddy")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Run,
    LoginUrl,
    LoginPoll,
    Key {
        #[command(subcommand)]
        action: KeyAction,
    },
}

#[derive(Subcommand)]
enum KeyAction {
    Add {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "unlimited")]
        tokens: String,
        #[arg(long, default_value = "unlimited")]
        requests: String,
        #[arg(long, default_value = "0")]
        rpm: u64,
        #[arg(long, default_value = "none")]
        reset: String,
        #[arg(long, default_value = "03:00")]
        reset_time: String,
    },
    List,
    Revoke { id: String },
    Topup {
        id: String,
        #[arg(long)]
        tokens: String,
    },
    Reset { id: String },
    Delete { id: String },
}

async fn run_login_url() {
    let transport = build_transport().await;
    match crate::wb::auth::start_login(&transport).await {
        Ok((state, url)) => {
            let path = std::path::Path::new("auths");
            let _ = std::fs::create_dir_all(path);
            let record = serde_json::json!({"state": state});
            let _ = std::fs::write("auths/login-state.json", record.to_string());
            lg("The login link is ready and stays valid for a few minutes");
            lg(&format!("Open this link in any browser to approve the login {}", url));
            ly("After the browser login is done run the poll command to save the account");
        }
        Err(err) => lr(&format!("The login link could not be created: {}", err)),
    }
}

async fn run_login_poll() {
    let transport = build_transport().await;
    let state = match std::fs::read_to_string("auths/login-state.json") {
        Ok(text) => {
            let value: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            value.get("state").and_then(|item| item.as_str()).unwrap_or("").to_string()
        }
        Err(_) => String::new(),
    };
    if state.is_empty() {
        lr("No pending login state was found and the link command must run first");
        return;
    }
    match crate::wb::auth::poll_login(&transport, &state).await {
        Ok(auth) => match crate::wb::auth::save(&auth) {
            Ok(path) => {
                let _ = std::fs::remove_file("auths/login-state.json");
                lg(&format!("The account {} was saved at {}", auth.nickname, path));
                ly("Restart the bridge so the new account joins the pool");
            }
            Err(err) => lr(&format!("The account could not be saved: {}", err)),
        },
        Err(err) => lr(&format!("The login poll was not completed: {}", err)),
    }
}

async fn build_transport() -> crate::net::transport::Transport {
    let proxies = match crate::net::proxy::read(std::path::Path::new(crate::support::consts::PROXY_FILE)) { Ok(items) => items, Err(_) => Vec::new() };
    let proxy_url = proxies.first().map(|proxy| proxy.url.clone());
    match crate::net::transport::Transport::discover(proxy_url) {
        Ok(transport) => transport,
        Err(err) => {
            lr(&format!("The transport helper could not start: {}", err));
            std::process::exit(1);
        }
    }
}

#[tokio::main]
async fn main() {
    arm();

    let cli = Cli::parse();
    match cli.command {
        Commands::Key { action } => run_key(action).await,
        Commands::LoginUrl => run_login_url().await,
        Commands::LoginPoll => run_login_poll().await,
        Commands::Run => run_server().await,
    }
}

async fn run_key(action: KeyAction) {
    let ledger = match Ledger::load(std::path::Path::new(KEYS_FILE)) {
        Ok(ledger) => ledger,
        Err(err) => {
            lr(&format!("The key store could not be opened: {}", err));
            std::process::exit(1);
        }
    };

    match action {
        KeyAction::Add {
            name,
            tokens,
            requests,
            rpm,
            reset,
            reset_time,
        } => {
            let tokens = match crate::admin::keys::parse_tokens(&tokens) {
                Ok(value) => value,
                Err(err) => {
                    lr(&err.to_string());
                    return;
                }
            };
            let requests = match crate::admin::keys::parse_count(&requests) {
                Ok(value) => value,
                Err(err) => {
                    lr(&err.to_string());
                    return;
                }
            };
            let reset = if reset.is_empty() { "none" } else { &reset };
            if !matches!(reset, "none" | "daily" | "weekly" | "monthly") {
                lr("The reset cycle must be none, daily, weekly or monthly");
                return;
            }
            let now = crate::admin::keys::now_secs();
            let key = crate::admin::keys::Key {
                id: crate::admin::keys::new_secret().replace("wb_", "id_"),
                secret: crate::admin::keys::new_secret(),
                name,
                status: String::from("active"),
                rpm,
                quota: crate::admin::keys::Quota {
                    tokens,
                    requests,
                    used_tokens: 0,
                    used_requests: 0,
                    reset: reset.to_string(),
                    reset_time,
                    last_reset: now,
                },
                created: now,
            };
            let secret = key.secret.clone();
            let masked = crate::admin::keys::mask(&secret);
            match ledger.add(key).await {
                Ok(()) => {
                    lg("A new API key was created");
                    ly(&format!("Store this secret once: {}", secret));
                    println!("{}", masked);
                }
                Err(err) => {
                    lr(&format!("The key could not be saved: {}", err));
                }
            }
        }
        KeyAction::List => {
            let store = ledger.store.lock().await;
            if store.keys.is_empty() {
                ly("No API keys exist yet, create one with key add");
                return;
            }
            for key in &store.keys {
                let status = if key.status == "active" { "active" } else { "revoked" };
                println!(
                    "{:<28} {:<12} {:<8} tokens {}/{}{} rpm {} reset {}",
                    key.id,
                    key.name,
                    status,
                    key.quota.used_tokens,
                    if key.quota.tokens == 0 {
                        "unlimited".to_string()
                    } else {
                        key.quota.tokens.to_string()
                    },
                    if key.quota.tokens > 0 {
                        format!(" ({:.1}%)", 100.0 * key.quota.used_tokens as f64 / key.quota.tokens as f64)
                    } else {
                        String::new()
                    },
                    key.rpm,
                    key.quota.reset,
                );
            }
        }
        KeyAction::Revoke { id } => match ledger.set_status(&id, "revoked").await {
            Ok(()) => lg(&format!("The key {} was revoked", id)),
            Err(err) => lr(&format!("The key could not be revoked: {}", err)),
        },
        KeyAction::Topup { id, tokens } => {
            let tokens = match crate::admin::keys::parse_tokens(&tokens) {
                Ok(value) => value,
                Err(err) => {
                    lr(&err.to_string());
                    return;
                }
            };
            match ledger.topup(&id, tokens).await {
                Ok(()) => lg(&format!("The key {} received {} extra tokens", id, tokens)),
                Err(err) => lr(&format!("The key could not be topped up: {}", err)),
            }
        }
        KeyAction::Reset { id } => match ledger.reset_counters(&id).await {
            Ok(()) => lg(&format!("The counters of key {} were reset", id)),
            Err(err) => lr(&format!("The counters could not be reset: {}", err)),
        },
        KeyAction::Delete { id } => match ledger.remove(&id).await {
            Ok(()) => lg(&format!("The key {} was deleted", id)),
            Err(err) => lr(&format!("The key could not be deleted: {}", err)),
        },
    }
}

async fn run_server() {
    print_banner();

    let config = match crate::config::Config::load() {
        Ok(config) => config,
        Err(err) => {
            lr(&format!("The configuration could not be loaded: {}", err));
            std::process::exit(1);
        }
    };

    let proxies = match crate::net::proxy::read(std::path::Path::new(PROXY_FILE)) {
        Ok(proxies) => proxies,
        Err(err) => {
            lr(&format!("The proxy file could not be loaded: {}", err));
            std::process::exit(1);
        }
    };
    if proxies.is_empty() {
        ly("Running in direct mode without a proxy");
    } else {
        ly(&format!("Proxying through {}", proxies.first().map(|proxy| proxy.masked()).unwrap_or_default()));
    }

    let accounts = match Account::load_all() {
        Ok(accounts) => accounts,
        Err(err) => {
            lr(&format!("The cookie folder could not be read: {}", err));
            std::process::exit(1);
        }
    };
    ly(&format!("Loaded {} cookie account(s)", accounts.len()));

    let proxy_url = proxies.first().map(|proxy| proxy.url.clone());
    let transport = match crate::net::transport::Transport::discover(proxy_url) {
        Ok(transport) => transport,
        Err(err) => {
            lr(&format!("The transport helper could not start: {}", err));
            std::process::exit(1);
        }
    };
    lg(&format!("Transport helper is running under {}", transport.python()));

    let mut accounts = accounts;
    for account in &mut accounts {
        let mut resolved = None;
        if !account.uid.is_empty() {
            lg(&format!(
                "Account {} keeps the stored identity without a network lookup",
                account.masked()
            ));
            continue;
        }
        for attempt in 1..=3 {
            match crate::wb::conv::resolve_uid(&transport, &account.cookie, &account.access_token).await {
                Ok(uid) => {
                    resolved = Some(uid);
                    break;
                }
                Err(err) => {
                    lr(&format!(
                        "Account {} lookup attempt {} of 3 failed: {}",
                        account.masked(),
                        attempt,
                        err
                    ));
                    if attempt < 3 {
                        let wait = attempt * 15;
                        lg(&format!(
                            "Account {} lookup waits {} seconds before the next attempt",
                            account.masked(),
                            wait
                        ));
                        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                    }
                }
            }
        }
        match resolved {
            Some(uid) => {
                account.uid = uid;
                lg(&format!("Account {} is ready", account.masked()));
            }
            None => {
                lr(&format!(
                    "Account {} keeps the stored identity after the lookup could not be completed",
                    account.masked()
                ));
            }
        }
    }
    let accounts: Vec<Account> = accounts
        .into_iter()
        .filter(|account| !account.uid.is_empty())
        .collect();
    if accounts.is_empty() {
        lr("No usable account was found in the data files");
        std::process::exit(1);
    }

    let ledger = match Ledger::load(std::path::Path::new(KEYS_FILE)) {
        Ok(ledger) => ledger,
        Err(err) => {
            lr(&format!("The key store could not be opened: {}", err));
            std::process::exit(1);
        }
    };

    let rotation = Rotation::parse(&config.bridge.rotation);
    ly(&format!(
        "Rotation mode is set to {}",
        config.bridge.rotation
    ));
    ly(&format!(
        "Cycle interval is {} second(s)",
        config.settings.sleep_seconds
    ));

    let bridge = BridgeState {
        accounts: Arc::new(accounts),
        rotation,
        delete_session: config.bridge.delete_session,
        ledger: ledger.clone(),
        rotator: Arc::new(crate::bridge::rotator::Rotator::default()),
        transport: transport.clone(),
        model_cache: Arc::new(tokio::sync::Mutex::new(None)),
        turn_gate: Arc::new(tokio::sync::Mutex::new(())),
        cooldowns: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
        sessions: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
        session_reuse: config.bridge.session_reuse,
        auth_runtime: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
        proxy_pool: Arc::new(proxies.iter().map(|proxy| proxy.url.clone()).collect()),
        proxy_counter: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        round_robin_proxy: config.bridge.round_robin_proxy,
        admin_key: config.admin_key.clone(),
    };

    let admin_state = crate::admin::api::AdminState {
        ledger,
        admin_key: config.admin_key.clone(),
    };

    let app = crate::bridge::server::build_app(bridge)
        .merge(crate::admin::api::router(admin_state))
        .merge(crate::admin::web::router());

    let addr = format!("0.0.0.0:{}", config.bridge.port);
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(listener) => listener,
        Err(err) => {
            lr(&format!("The bridge port {} could not be bound: {}", addr, err));
            std::process::exit(1);
        }
    };
    lg(&format!("The bridge is listening on {}", addr));
    {
        let keep_transport = transport.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(1800)).await;
                let entries = match std::fs::read_dir("auths") {
                    Ok(entries) => entries,
                    Err(_) => continue,
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|item| item.to_str()) != Some("json") {
                        continue;
                    }
                    if path.file_name().and_then(|item| item.to_str()) == Some("login-state.json") {
                        continue;
                    }
                    match crate::wb::auth::load(&path) {
                        Ok(mut file) => {
                            if crate::wb::auth::needs_refresh(&file) {
                                match crate::wb::auth::refresh(&keep_transport, &mut file).await {
                                    Ok(_) => lg(&format!("The keepalive loop refreshed the token for account {}", file.nickname)),
                                    Err(_) => lr(&format!("The keepalive loop could not refresh the token for account {}", file.nickname)),
                                }
                            }
                        }
                        Err(_) => continue,
                    }
                }
            }
        });
    }
    ly("Open /admin to manage API keys in the web panel");

    tokio::spawn(async {
        if tokio::signal::ctrl_c().await.is_ok() {
            println!();
            lr("Script stopped by user");
            std::process::exit(0);
        }
    });

    if let Err(err) = axum::serve(listener, app).await {
        lr(&format!("The bridge server stopped unexpectedly: {}", err));
    }
}

fn print_banner() {
    crate::support::banner::print_banner();
}