// A deterministic HTTP model fixture. Exercises real runner orchestration, not model quality.
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';

export async function startImprovementModel(): Promise<{ url: string; stop(): void }> {
  const server = createServer(async (req, res) => {
    let body = '';
    for await (const chunk of req) body += String(chunk);
    const request = JSON.parse(body) as { messages?: { role: string; content: string }[]; tools?: unknown[] };
    const messages = request.messages ?? [];
    const system = messages.filter((message) => message.role === 'system').map((message) => message.content).join('\n');
    const user = messages.filter((message) => message.role === 'user').map((message) => message.content).join('\n');
    let answer = '12';
    if (system.startsWith('Propose one instruction-only improvement')) {
      if (body.includes('HOLDOUT:')) throw new Error('Private cases leaked to proposer');
      answer = JSON.stringify({ instructions: '# note\nPreserve units and greetings.', rationale: 'The selected source omitted units.' });
    } else if (user.includes('HOLDOUT:hello')) answer = 'hello';
    else if (user.includes('HOLDOUT:12 km')) answer = system.includes('Preserve units and greetings') ? '12 km' : '12';
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ choices: [{ message: { role: 'assistant', content: answer }, finish_reason: 'stop' }], usage: { prompt_tokens: 20, completion_tokens: 10, total_tokens: 30 } }));
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  return { url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/v1`, stop: () => server.close() };
}
