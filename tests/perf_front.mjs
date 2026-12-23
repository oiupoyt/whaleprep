// An HTTP/2 front for tests/perf.py, like the one phones reach in real life. Takes: port, server port, key file, certificate file.
import { createSecureServer } from 'node:http2';
import { request } from 'node:http';
import { readFileSync } from 'node:fs';
const [port, to, key, cert] = process.argv.slice(2);
createSecureServer({ key: readFileSync(key), cert: readFileSync(cert), allowHTTP1: true }, (req, res) => {
  const headers = Object.fromEntries(Object.entries(req.headers).filter(([k]) => !k.startsWith(':') && k !== 'connection'));
  const up = request({ port: to, host: '127.0.0.1', method: req.method, path: req.url, headers: { ...headers, host: req.headers[':authority'] || req.headers.host } }, reply => {
    const back = Object.fromEntries(Object.entries(reply.headers).filter(([k]) => !['connection', 'keep-alive', 'transfer-encoding'].includes(k)));
    res.writeHead(reply.statusCode, back);
    reply.pipe(res);
  });
  up.on('error', () => res.destroy());
  req.pipe(up);
}).listen(Number(port), '127.0.0.1', () => console.log('ready'));
