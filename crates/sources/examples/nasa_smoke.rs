//! Exercise the NASA image and footage sources on their own.
//!
//! Against the mock server (offline, what CI can run):
//!
//!     node tools/mock-server.mjs & CLIPCUT_SOURCES_MOCK_BASE=http://127.0.0.1:<port> \
//!       cargo run -p clipcut-sources --example nasa_smoke
//!
//! Against NASA's real library (sends the query to images-api.nasa.gov):
//!
//!     cargo run -p clipcut-sources --example nasa_smoke -- --live "mars rover"
//!
//! Prints every candidate it finds, downloads the first NASA one and shows
//! the credit line that would go into `credits.txt`.

use clipcut_core::{Candidate, Config, KeyPool, Paths, Tools, VisualKind, VisualPlan};
use clipcut_sources::Sources;

/// Queries that must never yield a usable candidate, even in mock mode.
const REJECTED: [&str; 3] = [
    "mars mock-thirdparty",
    "mars mock-outsider",
    "mars mock-logo",
];

fn image_plan(query: &str) -> VisualPlan {
    plan(VisualKind::Image, query)
}

fn stock_plan(query: &str) -> VisualPlan {
    plan(VisualKind::Stock, query)
}

fn plan(kind: VisualKind, query: &str) -> VisualPlan {
    VisualPlan {
        kind,
        query: query.to_string(),
        alt_queries: Vec::new(),
        on_screen_text: None,
        icon: None,
        meme: None,
        quote: None,
        sfx: None,
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("clipcut_sources=debug")
        .with_target(false)
        .try_init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let live = args.iter().any(|a| a == "--live");
    anyhow::ensure!(
        live || std::env::var("CLIPCUT_SOURCES_MOCK_BASE").is_ok(),
        "set CLIPCUT_SOURCES_MOCK_BASE, or pass --live to query NASA itself"
    );
    let query = args
        .iter()
        .position(|a| a == "--live")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| "mars rover".to_string());

    let home = std::env::temp_dir().join("clipcut-nasa-smoke");
    let paths = Paths::resolve(Some(home.clone()));
    paths.ensure()?;
    let config = Config::default();
    let keys = KeyPool::load(paths.keys_file())?;
    let tools = Tools::detect(&config, &paths);
    let sources = Sources::new(config, keys, paths, tools);

    let plan = image_plan(&query);
    let found = sources.candidates(VisualKind::Image, &plan, 8).await?;
    let nasa: Vec<Candidate> = found
        .iter()
        .filter(|c| c.provider == "nasa")
        .cloned()
        .collect();
    println!(
        "query {query:?}: {} candidates, {} from NASA",
        found.len(),
        nasa.len()
    );
    for c in &nasa {
        println!(
            "  {} — {} ({}x{})\n    {}",
            c.title,
            c.extra["creator"],
            c.width.unwrap_or(0),
            c.height.unwrap_or(0),
            c.page_url
        );
    }
    if !live {
        let mut ok = !nasa.is_empty();
        for q in REJECTED {
            let plan = image_plan(q);
            let n = sources
                .candidates(VisualKind::Image, &plan, 8)
                .await?
                .iter()
                .filter(|c| c.provider == "nasa")
                .count();
            println!("  {q:?}: {n} NASA candidates (want 0)");
            ok &= n == 0;
        }
        anyhow::ensure!(ok, "mock expectations not met");
    }
    // `mars mock-video` is a footage record: offered as stock and downloadable.
    let stock = sources
        .candidates(VisualKind::Stock, &stock_plan("mars mock-video"), 8)
        .await?;
    let footage: Vec<Candidate> = stock
        .iter()
        .filter(|c| c.provider == "nasa")
        .cloned()
        .collect();
    println!(
        "stock for {:?}: {} candidates, {} from NASA",
        "mars mock-video",
        stock.len(),
        footage.len()
    );
    if !live {
        anyhow::ensure!(
            footage.len() == 1 && footage[0].kind == VisualKind::Stock,
            "mock footage not found: {footage:?}"
        );
        let a = sources
            .fetch(&footage[0], &home.join("asset"), "nasa-video", None, None)
            .await?;
        println!(
            "downloaded {} ({} s)\n  credit: {}",
            a.path,
            a.duration_s.unwrap_or(0.0),
            a.credit
        );
    }

    let dest = home.join("asset");
    std::fs::create_dir_all(&dest)?;
    if let Some(c) = nasa.first() {
        let a = sources.fetch(c, &dest, "nasa", None, None).await?;
        let full = dest.parent().unwrap().join(&a.path);
        println!(
            "downloaded {} ({} bytes, {}x{})\n  credit: {}",
            a.path,
            std::fs::metadata(full)?.len(),
            a.width,
            a.height,
            a.credit
        );
    }
    Ok(())
}
