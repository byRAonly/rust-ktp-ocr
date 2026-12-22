# ---- Stage 1: build (Rust ada di dalam image, tidak perlu install di host) ----
FROM rust:1-trixie AS builder
WORKDIR /app

# Cache dependency terlebih dahulu (Cargo.lock dipakai agar build reproducible)
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release --locked || true
RUN rm -rf src

COPY src ./src
RUN touch src/main.rs && cargo build --release --locked

# ---- Stage 2: runtime kecil + model (100% offline saat runtime) ----
FROM debian:trixie-slim

# Model deteksi PP-OCRv6 small diunduh saat build dan diverifikasi SHA-256-nya.
ARG DET_MODEL_URL="https://huggingface.co/arankays/pp-ocrv6-small-onnx/resolve/main/onnx/PP-OCRv6_det_small.onnx"
ARG DET_MODEL_SHA256="090f04abcd9d9a7498bc4ebf677e4cb9bdce1fe4197ddb7e529f1ef44e1ff94f"

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    libstdc++6 \
    libgomp1 \
    && mkdir -p /app/models/ppocrv6 \
    && curl -fsSL -o /app/models/ppocrv6/det.onnx "${DET_MODEL_URL}" \
    && echo "${DET_MODEL_SHA256}  /app/models/ppocrv6/det.onnx" | sha256sum -c - \
    && apt-get purge -y --auto-remove curl \
    && rm -rf /var/lib/apt/lists/*

# Model recognition hasil fine-tuning e-KTP + kamusnya, langsung dari repo (sama dengan yang di-mount compose).
COPY models/ktp_rec.onnx /app/models/ppocrv6/rec.onnx
COPY models/ktp_dict.txt /app/models/ppocrv6/dict.txt

COPY --from=builder /app/target/release/rest-api /usr/local/bin/rest-api

# Jalankan sebagai user non-root.
RUN useradd --system --no-create-home --uid 10001 app
USER app

ENV RUST_LOG=info \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8080 \
    OCR_MODEL_DIR=/app/models/ppocrv6
EXPOSE 8080
CMD ["rest-api"]
