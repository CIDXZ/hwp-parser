// A Cloudflare Worker that converts .hwp / .hwpx uploads.
//
//   curl --data-binary @report.hwp "https://<your-worker>/?format=md"
//
// format: md (default), txt or html.

import { initSync, hwpToHtml, hwpToMarkdown, hwpToText } from 'hwp-parser/web';
import wasm from 'hwp-parser/web/hwp_parser_bg.wasm';

// Instantiate once per isolate, not per request.
initSync({ module: wasm });

const TYPES = {
  md: 'text/markdown; charset=utf-8',
  txt: 'text/plain; charset=utf-8',
  html: 'text/html; charset=utf-8',
};

export default {
  async fetch(request) {
    if (request.method !== 'POST') {
      return new Response('POST an .hwp or .hwpx file as the request body. ?format=md|txt|html\n', { status: 405 });
    }
    const format = new URL(request.url).searchParams.get('format') || 'md';
    if (!TYPES[format]) {
      return new Response('format must be md, txt or html\n', { status: 400 });
    }
    const bytes = new Uint8Array(await request.arrayBuffer());
    try {
      const out = format === 'html' ? hwpToHtml(bytes) : format === 'txt' ? hwpToText(bytes) : hwpToMarkdown(bytes);
      return new Response(out, { headers: { 'content-type': TYPES[format] } });
    } catch (e) {
      return new Response(`${e}\n`, { status: 422 });
    }
  },
};
