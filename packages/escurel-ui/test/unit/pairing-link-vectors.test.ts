import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  classifyDesktopPairInput,
  classifyMobilePairInput,
  extractPairingLinkFromSharedText,
  looksLikePairingLink,
  PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE,
  PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE,
  PAIRING_LINK_V3_UPDATE_MESSAGE,
  parsePairingLinkV3,
  validateHttpsOrigin,
  validateHttpsOriginInfo,
} from '../../src/shared/pairingLink';

interface VectorExpectOk {
  ok: true;
  version: number;
  purpose: 'escurel.node' | 'escurel.companion';
  origin: string;
  host: string;
  port: number | null;
  display_host: string;
  id: string;
  c: string;
  k: string | null;
  ok_pin: string | null;
  exp: number;
  ws: string | null;
  name: string | null;
}

interface VectorExpectErr {
  ok: false;
  error_kind: string;
  message_contains?: string;
}

interface PairingVector {
  id: string;
  input: string;
  allow_insecure_local_dev?: boolean;
  expect: VectorExpectOk | VectorExpectErr;
}

const VECTORS_PATH = resolve(__dirname, '../../../../tests/pairing_vectors.json');
const VECTOR_DOC = JSON.parse(readFileSync(VECTORS_PATH, 'utf8')) as {
  version: number;
  cases: PairingVector[];
};

describe('normative shared pairing_vectors.json parity (TypeScript)', () => {
  it('loads the full normative vector suite', () => {
    expect(VECTOR_DOC.version).toBe(1);
    expect(VECTOR_DOC.cases.length).toBeGreaterThanOrEqual(50);
  });

  for (const vec of VECTOR_DOC.cases) {
    it(`vector: ${vec.id}`, () => {
      const res = parsePairingLinkV3(vec.input, {
        allowInsecureLocalDev: Boolean(vec.allow_insecure_local_dev),
      });
      if (vec.expect.ok) {
        expect(res.ok, `expected ok for ${vec.id}, got ${JSON.stringify(res)}`).toBe(true);
        if (!res.ok) return;
        expect(res.value.version).toBe(vec.expect.version);
        expect(res.value.purpose).toBe(vec.expect.purpose);
        expect(res.value.origin).toBe(vec.expect.origin);
        expect(res.value.host).toBe(vec.expect.host);
        expect(res.value.port).toBe(vec.expect.port);
        expect(res.value.displayHost).toBe(vec.expect.display_host);
        expect(res.value.id).toBe(vec.expect.id);
        expect(res.value.code).toBe(vec.expect.c);
        expect(res.value.gatewayKeyPin).toBe(vec.expect.k);
        expect(res.value.ownerKeyPin).toBe(vec.expect.ok_pin);
        expect(res.value.exp).toBe(vec.expect.exp);
        expect(res.value.workspace).toBe(vec.expect.ws);
        expect(res.value.name).toBe(vec.expect.name);
      } else {
        expect(res.ok, `expected error for ${vec.id}, got ${JSON.stringify(res)}`).toBe(false);
        if (res.ok) return;
        expect(res.error.kind).toBe(vec.expect.error_kind);
        if (vec.expect.message_contains) {
          expect(res.error.message).toContain(vec.expect.message_contains);
        }
      }
    });
  }
});

describe('universal handling matrix & share-sheet interception', () => {
  const validNodeV3 =
    'https://xn--mnchen-3ya.example:8443/pair#v=3&purpose=escurel.node&id=pair_1&c=SECRET_NODE_CODE_999&k=XhG4MOzi6RfAb7j-5iRiVNZd6NYP3ixn7W21NH15RkI&exp=4102444800&ws=personal&name=FakeName';
  const validCompV3 =
    'https://xn--bcher-kva.example:9443/pair#v=3&purpose=escurel.companion&id=comp_1&c=SECRET_COMP_CODE_888&ok=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef&exp=4102444800&ws=personal&name=My%20Mac';

  it('mobile switches escurel.node to Sign in with plain copy and never retains c or k', () => {
    const res = classifyMobilePairInput(validNodeV3);
    expect(res.kind).toBe('gateway_desktop_link');
    if (res.kind !== 'gateway_desktop_link') return;
    expect(res.origin).toBe('https://xn--mnchen-3ya.example:8443');
    expect(res.displayHost).toBe('xn--mnchen-3ya.example:8443');
    expect(res.message).toBe(PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE);
    const serialized = JSON.stringify(res);
    expect(serialized).not.toContain('SECRET_NODE_CODE_999');
    expect(serialized).not.toContain('XhG4MOzi6RfAb7j-5iRiVNZd6NYP3ixn7W21NH15RkI');
    expect(serialized).not.toContain('pair_1');
  });

  it('mobile handles escurel.companion v=3 with punycode displayHost preserved', () => {
    const res = classifyMobilePairInput(validCompV3);
    expect(res.kind).toBe('companion_v3');
    if (res.kind !== 'companion_v3') return;
    expect(res.displayHost).toBe('xn--bcher-kva.example:9443');
    expect(res.name).toBe('My Mac');
    expect(res.ownerKeyPin).toBe('0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef');
  });

  it('desktop politely refuses escurel.companion v=3 and legacy escurel://pair without exposing c', () => {
    const r1 = classifyDesktopPairInput(validCompV3);
    expect(r1.kind).toBe('companion_refusal');
    if (r1.kind === 'companion_refusal') {
      expect(r1.message).toBe(PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE);
      expect(JSON.stringify(r1)).not.toContain('SECRET_COMP_CODE_888');
    }

    const r2 = classifyDesktopPairInput(
      'escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&code=LEGACY_COMP_SECRET',
    );
    expect(r2.kind).toBe('companion_refusal');
    expect(JSON.stringify(r2)).not.toContain('LEGACY_COMP_SECRET');
  });

  it('both mobile and desktop return update guidance for unknown v or purpose', () => {
    const futureV4 =
      'https://gateway.escurel.io/pair#v=4&purpose=escurel.node&id=p1&c=SECRET&k=XhG4MOzi6RfAb7j-5iRiVNZd6NYP3ixn7W21NH15RkI&exp=4102444800';
    const m = classifyMobilePairInput(futureV4);
    const d = classifyDesktopPairInput(futureV4);
    expect(m).toEqual({ kind: 'unsupported', message: PAIRING_LINK_V3_UPDATE_MESSAGE });
    expect(d).toEqual({ kind: 'unsupported', message: PAIRING_LINK_V3_UPDATE_MESSAGE });
  });

  it('share-sheet extractor intercepts v=3 and legacy pairing links in chat, multiline, and Markdown', () => {
    expect(looksLikePairingLink(validNodeV3)).toBe(true);
    expect(looksLikePairingLink(validCompV3)).toBe(true);
    expect(looksLikePairingLink(`${validNodeV3}\nSent from iPhone`)).toBe(false);
    expect(looksLikePairingLink(`${validNodeV3} expires in 2m`)).toBe(false);
    expect(looksLikePairingLink('https://example.com/blog#intro')).toBe(false);
    expect(extractPairingLinkFromSharedText(`Tap to pair: <${validNodeV3}>.`)).toBe(validNodeV3);
    expect(extractPairingLinkFromSharedText(`${validNodeV3}\nSent from iPhone`)).toBe(validNodeV3);
    expect(extractPairingLinkFromSharedText(`${validNodeV3} expires in 2m`)).toBe(validNodeV3);
    expect(extractPairingLinkFromSharedText(`[Pair Desktop](${validNodeV3})`)).toBe(validNodeV3);
    expect(extractPairingLinkFromSharedText(`link:${validNodeV3}`)).toBe(validNodeV3);
    const ipv6Comp =
      'https://[2001:db8::1]:8443/pair#v=3&purpose=escurel.companion&id=c1&c=sec1&ok=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef&exp=4102444800';
    expect(extractPairingLinkFromSharedText(`[Pair IPv6](${ipv6Comp})`)).toBe(ipv6Comp);
    expect(
      extractPairingLinkFromSharedText(
        '[Phone](escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&code=abc123)',
      ),
    ).toBe('escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&code=abc123');
    // Turkish dotted capital 'İ' (U+0130) expands to 2 code units under toLowerCase(); ASCII lowercasing preserves 1:1 indices!
    expect(extractPairingLinkFromSharedText(`İstanbul ${validNodeV3}`)).toBe(validNodeV3);
    expect(extractPairingLinkFromSharedText(`İSTANBUL\n${validCompV3}`)).toBe(validCompV3);
    expect(extractPairingLinkFromSharedText('Regular note about meeting at 3pm')).toBeNull();
  });

  it('preserves non-BMP UTF-16 surrogate pairs (emoji) in name identically to Rust/C++ and rejects lone surrogates', () => {
    const emojiLink =
      'https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p_emoji&c=CODE1&k=XhG4MOzi6RfAb7j-5iRiVNZd6NYP3ixn7W21NH15RkI&exp=4102444800&name=Mac💻';
    const parsed = parsePairingLinkV3(emojiLink);
    expect(parsed.ok).toBe(true);
    if (parsed.ok) {
      expect(parsed.value.name).toBe('Mac💻');
    }

    const loneSurrogateLink =
      'https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p_bad&c=CODE1&k=XhG4MOzi6RfAb7j-5iRiVNZd6NYP3ixn7W21NH15RkI&exp=4102444800&name=Mac\uD83D';
    const bad = parsePairingLinkV3(loneSurrogateLink);
    expect(bad.ok).toBe(false);
    if (!bad.ok) {
      expect(bad.error.kind).toBe('invalid_format');
    }
  });

  it('rejects percent-encoded and uppercase legacy token= parameters on both mobile and desktop', () => {
    for (const badLegacyComp of [
      'escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&%74oken=perm_tok',
      'escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&TOKEN=perm_tok',
    ]) {
      expect(classifyMobilePairInput(badLegacyComp).kind).toBe('invalid');
    }
    for (const badLegacyNode of [
      'escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&%74oken=perm_tok',
      'escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&TOKEN=perm_tok',
    ]) {
      expect(classifyDesktopPairInput(badLegacyNode).kind).toBe('invalid');
    }
  });
});

describe('validateHttpsOriginInfo (P2-36 prep parity with pair-link.js)', () => {
  it('normalizes valid https origins and preserves punycode displayHost + non-default ports', () => {
    expect(validateHttpsOriginInfo('https://gateway.escurel.io/')).toEqual({
      origin: 'https://gateway.escurel.io',
      displayHost: 'gateway.escurel.io',
    });
    expect(validateHttpsOriginInfo('  HTTPS://Gateway.Escurel.IO:443/  ')).toEqual({
      origin: 'https://gateway.escurel.io',
      displayHost: 'gateway.escurel.io',
    });
    expect(validateHttpsOriginInfo('https://xn--bcher-kva.example:8443')).toEqual({
      origin: 'https://xn--bcher-kva.example:8443',
      displayHost: 'xn--bcher-kva.example:8443',
    });
    expect(validateHttpsOriginInfo('https://[2001:DB8::1]:8443/')).toEqual({
      origin: 'https://[2001:db8::1]:8443',
      displayHost: '[2001:db8::1]:8443',
    });
    expect(validateHttpsOriginInfo('https://[2001:db8::1]:443')).toEqual({
      origin: 'https://[2001:db8::1]',
      displayHost: '[2001:db8::1]',
    });
    expect(validateHttpsOriginInfo('https://127.0.0.1:9443')).toEqual({
      origin: 'https://127.0.0.1:9443',
      displayHost: '127.0.0.1:9443',
    });
    // Backwards-compatible alias keeps identical behavior.
    expect(validateHttpsOrigin('https://gateway.escurel.io:8443/')).toEqual(
      validateHttpsOriginInfo('https://gateway.escurel.io:8443/'),
    );
  });

  it('rejects insecure schemes, paths, queries, fragments, userinfo, backslashes, non-ASCII, and invalid ports', () => {
    for (const bad of [
      '',
      '   ',
      'http://gateway.escurel.io',
      'https://user:pass@gateway.escurel.io',
      'https://gateway.escurel.io/extra',
      'https://gateway.escurel.io?foo=1',
      'https://gateway.escurel.io#frag',
      'https://gateway.escurel.io\\evil',
      'https://bücher.example',
      'https://gateway.escurel.io:0',
      'https://gateway.escurel.io:65536',
      'https://gateway.escurel.io:0443',
      'https://gateway.escurel.io\n',
      'https://[fe80::1%eth0]',
      'https://[2001:db8::1]extra',
      'https://0127.0.0.1',
    ]) {
      expect(validateHttpsOriginInfo(bad), `expected null for ${JSON.stringify(bad)}`).toBeNull();
    }
  });
});
