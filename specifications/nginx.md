# Gravitle - nginx

## Logs sample
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/render.js HTTP/1.1" 304 0 "http://localhost:82/moonlighter/index.js" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/step.js HTTP/1.1" 304 0 "http://localhost:82/moonlighter/index.js" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/draw.js HTTP/1.1" 304 0 "http://localhost:82/moonlighter/step.js" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/consts.js HTTP/1.1" 304 0 "http://localhost:82/moonlighter/webgpu.js" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/particle.js HTTP/1.1" 304 0 "http://localhost:82/moonlighter/draw.js" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/generated/engine-2026-11-08_10-16-05_bg.wasm HTTP/1.1" 200 339159 "http://localhost:82/moonlighter/" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/shader/main.wgsl HTTP/1.1" 200 47 "http://localhost:82/moonlighter/" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/shader/common.wgsl HTTP/1.1" 200 3751 "http://localhost:82/moonlighter/" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/shader/vertex.wgsl HTTP/1.1" 200 4218 "http://localhost:82/moonlighter/" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"
front-1              | 192.168.144.1 - - [08/Nov/2026:10:18:21 +0000] "GET /moonlighter/shader/fragment.wgsl HTTP/1.1" 200 2440 "http://localhost:82/moonlighter/" "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:159.0) Gecko/20100101 Firefox/159.0" "-"


## Specs
Nginx logs for local dev should be shorter. 
By default, we don't care about the full browser print.
We do care about urls and return codes.
