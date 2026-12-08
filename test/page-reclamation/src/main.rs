use anyhow::{Context, Result, ensure};
use wasmtime::{Config, Engine, Store, StoreContextMut, component::*};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

const HOST: &str = "wasi-libc:allocator/page-reclamation@0.1.0";
const MIN_DISCARD_BYTES: u32 = 32 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
enum Scenario {
    Coalesce,
    Shrink,
    SmallRange,
}

#[derive(Clone, Copy, Debug)]
struct Case {
    scenario: Scenario,
    page: u32,
    accept: bool,
}

struct Host {
    case: Case,
    wasi: WasiCtx,
    table: ResourceTable,
    page_reads: u32,
    checkpoints: Vec<usize>,
    eligible: Vec<(u32, u32)>,
    discards: Vec<(u32, u32)>,
}

impl WasiView for Host {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

fn linker(engine: &Engine) -> Result<Linker<Host>> {
    let mut linker = Linker::new(engine);
    wasmtime_wasi::p3::add_to_linker(&mut linker)?;
    let mut host = linker.instance(HOST)?;
    host.func_wrap("page-size", |mut store: StoreContextMut<Host>, ()| {
        store.data_mut().page_reads += 1;
        Ok((store.data().case.page,))
    })?;
    host.func_wrap(
        "discard-pages",
        |mut store: StoreContextMut<Host>, range: (u32, u32)| {
            store.data_mut().discards.push(range);
            Ok((store.data().case.accept,))
        },
    )?;
    let mut root = linker.root();
    root.func_wrap("scenario", |store: StoreContextMut<Host>, ()| {
        Ok((store.data().case.scenario as u32,))
    })?;
    root.func_wrap("checkpoint", |mut store: StoreContextMut<Host>, ()| {
        let host = store.data_mut();
        host.checkpoints.push(host.discards.len());
        Ok(())
    })?;
    root.func_wrap(
        "free-range",
        |mut store: StoreContextMut<Host>, (start, end): (u32, u32)| {
            let host = store.data_mut();
            let page = host.case.page;
            if page != 0 {
                let start = start.div_ceil(page) * page;
                let end = end / page * page;
                if end >= start + MIN_DISCARD_BYTES {
                    host.eligible.push((start, end - start));
                }
            }
            Ok(())
        },
    )?;
    Ok(linker)
}

async fn run_case(engine: &Engine, pre: &InstancePre<Host>, case: Case) -> Result<()> {
    let mut store = Store::new(
        engine,
        Host {
            case,
            wasi: WasiCtx::builder().inherit_stderr().build(),
            table: ResourceTable::new(),
            page_reads: 0,
            checkpoints: Vec::new(),
            eligible: Vec::new(),
            discards: Vec::new(),
        },
    );
    let instance = pre.instantiate_async(&mut store).await?;
    let cli = instance
        .get_export_index(&mut store, None, "wasi:cli/run@0.3.2")
        .context("CLI interface")?;
    let run = instance
        .get_export_index(&mut store, Some(&cli), "run")
        .context("run export")?;
    let run = instance.get_typed_func::<(), (Result<(), ()>,)>(&mut store, &run)?;
    ensure!(
        run.call_async(&mut store, ()).await?.0.is_ok(),
        "command failed"
    );
    let host = store.data_mut();
    assert_eq!(host.page_reads, 1);
    if case.scenario == Scenario::Coalesce {
        assert_eq!(
            host.checkpoints.remove(0),
            0,
            "first free was below threshold"
        );
        if case.page == 4096 {
            assert_eq!(host.eligible.len(), 1);
            assert_eq!(host.eligible[0].1, MIN_DISCARD_BYTES);
        }
    }
    assert_eq!(host.checkpoints, [host.eligible.len()]);
    assert_eq!(host.discards, host.eligible);
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .context("pass the linked fixture component")?;
    let mut config = Config::new();
    config.wasm_component_model_async(true);
    config.wasm_component_model_threading(true);
    let engine = Engine::new(&config)?;
    let component = Component::from_file(&engine, path)?;
    let pre = linker(&engine)?.instantiate_pre(&component)?;
    let baseline = Case {
        scenario: Scenario::Coalesce,
        page: 4096,
        accept: true,
    };
    for case in [
        baseline,
        Case {
            scenario: Scenario::SmallRange,
            ..baseline
        },
        Case {
            scenario: Scenario::SmallRange,
            page: 1024,
            ..baseline
        },
        Case {
            scenario: Scenario::Shrink,
            page: 16384,
            ..baseline
        },
        Case {
            accept: false,
            ..baseline
        },
        Case {
            page: 0,
            ..baseline
        },
    ] {
        run_case(&engine, &pre, case)
            .await
            .with_context(|| format!("{case:?}"))?;
        println!("passed {case:?}");
    }
    Ok(())
}
