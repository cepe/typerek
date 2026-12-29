# Built from the repository root: docker build -f server/Dockerfile .

FROM node:20-alpine AS frontend
WORKDIR /frontend
# Baked into the bundle so that browsers can subscribe to push notifications.
ARG VITE_VAPID_PUBLIC_KEY=""
ENV VITE_VAPID_PUBLIC_KEY=${VITE_VAPID_PUBLIC_KEY}
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1-alpine AS backend
RUN apk add --no-cache build-base cmake
WORKDIR /server
COPY server/ ./
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/server/target \
    cargo build --release --locked && cp target/release/typerek /typerek

FROM alpine:3
ARG UID=1000
ARG GID=1000
RUN addgroup -g ${GID} typerek && adduser -D -u ${UID} -G typerek typerek \
    && install -d -o typerek -g typerek /data
COPY --from=backend /typerek /usr/local/bin/typerek
COPY public/favicon.ico public/robots.txt /public/
COPY --from=frontend /frontend/dist /public
ENV DATABASE_PATH=/data/typerek.sqlite3 PUBLIC_DIR=/public PORT=8000
USER typerek
VOLUME /data
EXPOSE 8000
HEALTHCHECK --interval=60s --timeout=3s --start-period=5s \
    CMD wget -q -O /dev/null "http://127.0.0.1:${PORT}/up"
ENTRYPOINT ["typerek"]
CMD ["serve"]
