FROM golang:1.24-alpine AS derle
WORKDIR /s
COPY . .
RUN CGO_ENABLED=0 go build -trimpath -ldflags="-s -w" -o /toplayici .

FROM scratch
COPY --from=derle /toplayici /toplayici
USER 65534:65534
EXPOSE 8130
ENTRYPOINT ["/toplayici"]
