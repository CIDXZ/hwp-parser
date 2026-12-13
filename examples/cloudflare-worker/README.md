# hwp-parser on Cloudflare Workers

A Worker that converts `.hwp` and `.hwpx` uploads to Markdown, text or HTML.

```sh
npm install
npx wrangler dev                 # local, on http://localhost:8787
npx wrangler deploy              # to your account
```

```sh
curl --data-binary @report.hwp  "http://localhost:8787/?format=md"
curl --data-binary @form.hwpx   "http://localhost:8787/?format=txt"
curl --data-binary @report.hwp  "http://localhost:8787/?format=html" > report.html
```

The whole upload is 391 KiB (172 KiB gzipped). On the free plan each request
gets 10 ms of CPU; typical documents take about 5 ms. Very large files can
take longer, see the main README.
