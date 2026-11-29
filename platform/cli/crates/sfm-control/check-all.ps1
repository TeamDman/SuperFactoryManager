Write-Host -ForegroundColor Yellow "Running format check..."
rustup run nightly -- cargo fmt --all --check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host -ForegroundColor Yellow "Running clippy..."
cargo clippy --locked --offline -p sfm-control --all-features -- -D warnings
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host -ForegroundColor Yellow "Running tests..."
cargo test --locked --offline -p sfm-control --all-features
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host -ForegroundColor Yellow "Checking generated Java..."
cargo run --locked --offline -p sfm-control --features codegen --bin sfm-codegen -- --check
exit $LASTEXITCODE
