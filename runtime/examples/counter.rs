use meshine_runtime::Runtime;
fn main() -> Result<(), String> {
    let mut runtime = Runtime::load(include_str!("../../examples/runtime/counter.yaml"))?;
    println!("{:?}", runtime.render()?);
    for _ in 0..2 {
        println!("{:?}", runtime.dispatch("increment", "click")?);
    }
    Ok(())
}
