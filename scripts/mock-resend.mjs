// Stand-in for the Resend API, used only by infra/deploy/compose.rehearsal.yaml.
// Stores each message as an .eml file so scripts/smoke.mjs can read the links.
import { writeFileSync } from 'node:fs';
import { createServer } from 'node:http';

createServer(async (request, response) => {
  if (request.headers.authorization !== `Bearer ${process.env.RESEND_API_KEY}`) {
    response.writeHead(401).end();
    return;
  }
  const chunks = [];
  for await (const chunk of request) chunks.push(chunk);
  const mail = JSON.parse(Buffer.concat(chunks).toString());
  const id = crypto.randomUUID();
  writeFileSync(`/mail/${Date.now()}-${id}.eml`, `To: ${mail.to}\r\nSubject: ${mail.subject}\r\n\r\n${mail.text}`);
  response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ id }));
}).listen(3000);
