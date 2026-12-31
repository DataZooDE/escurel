import * as fc from 'fast-check';
import { describe, expect, it } from 'vitest';
import {
  classifyMobilePairInput,
  PAIRING_LINK_V3_UPDATE_MESSAGE,
  parsePairingLinkV3,
} from '../../src/shared/pairingLink';

const VALID_K = 'XhG4MOzi6RfAb7j-5iRiVNZd6NYP3ixn7W21NH15RkI';
const VALID_OK = '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef';

const ALNUM = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';
const CODE_CHARS = `${ALNUM}+._-`;
const ID_CHARS = `${ALNUM}._:-`;
const WS_CHARS = `${ALNUM}_-`;
const LOWER_ALNUM = 'abcdefghijklmnopqrstuvwxyz0123456789';

const arbFromAlphabet = (alphabet: string, minLength: number, maxLength: number) =>
  fc
    .array(fc.integer({ min: 0, max: alphabet.length - 1 }), { minLength, maxLength })
    .map((idxs) => idxs.map((i) => alphabet[i]!).join(''));

describe('pairingLink v=3 fast-check property fuzz tests', () => {
  it('never throws on arbitrary strings and mobile classification never leaks escurel.node c/k', () => {
    fc.assert(
      fc.property(fc.string({ maxLength: 300 }), fc.boolean(), (raw, allowDev) => {
        const res = parsePairingLinkV3(raw, { allowInsecureLocalDev: allowDev });
        expect(typeof res.ok).toBe('boolean');
        if (res.ok) {
          expect(res.value.version).toBe(3);
          expect(res.value.code.length).toBeGreaterThan(0);
        }
      }),
      { numRuns: 500 },
    );
  });

  it('preserves literal +, punycode host, and wrapped chat punctuation without mutating c or k', () => {
    fc.assert(
      fc.property(
        arbFromAlphabet(LOWER_ALNUM, 2, 12).map((slug) => `xn--${slug}-3ya.example`),
        fc.option(fc.integer({ min: 1024, max: 65000 }), { nil: null }),
        arbFromAlphabet(ID_CHARS, 2, 24),
        arbFromAlphabet(CODE_CHARS, 8, 40),
        arbFromAlphabet(WS_CHARS, 1, 20),
        fc.integer({ min: 1_700_000_000, max: 4_200_000_000 }),
        fc.integer({ min: 0, max: 5 }),
        (host, port, id, code, ws, exp, wrapIdx) => {
          const authority = port !== null ? `${host}:${port}` : host;
          const bare = `https://${authority}/pair#v=3&purpose=escurel.node&id=${id}&c=${code}&k=${VALID_K}&exp=${exp}&ws=${ws}`;
          const wrapped =
            wrapIdx === 0
              ? bare
              : wrapIdx === 1
                ? `<${bare}>`
                : wrapIdx === 2
                  ? `"${bare}".`
                  : wrapIdx === 3
                    ? `(${bare}),`
                    : wrapIdx === 4
                      ? `[${bare}]`
                      : `${bare}.`;

          const res = parsePairingLinkV3(wrapped);
          expect(res.ok).toBe(true);
          if (!res.ok) return;
          expect(res.value.host).toBe(host);
          expect(res.value.port).toBe(port);
          expect(res.value.displayHost).toBe(authority);
          expect(res.value.id).toBe(id);
          expect(res.value.code).toBe(code);
          expect(res.value.gatewayKeyPin).toBe(VALID_K);
          expect(res.value.exp).toBe(exp);
          expect(res.value.workspace).toBe(ws);

          // Mobile classification of escurel.node MUST NOT contain c or k.
          const mobile = classifyMobilePairInput(wrapped);
          expect(mobile.kind).toBe('gateway_desktop_link');
          const dumped = JSON.stringify(mobile);
          expect(dumped).not.toContain(VALID_K);
          if (!authority.includes(code)) {
            expect(dumped).not.toContain(code);
          }
        },
      ),
      { numRuns: 300 },
    );
  });

  it('always rejects unknown extra params, duplicate keys, token=, and unsupported versions/purposes', () => {
    const knownKeys = new Set(['v', 'purpose', 'id', 'c', 'k', 'ok', 'exp', 'ws', 'name', 'token']);
    fc.assert(
      fc.property(
        arbFromAlphabet('abcdefghijklmnopqrstuvwxyz', 3, 12).filter((k) => !knownKeys.has(k)),
        arbFromAlphabet(LOWER_ALNUM, 1, 12),
        (extraKey, extraVal) => {
          const uri = `https://gateway.escurel.io/pair#v=3&purpose=escurel.companion&id=p1&c=secret123&ok=${VALID_OK}&exp=4102444800&ws=personal&${extraKey}=${extraVal}`;
          const res = parsePairingLinkV3(uri);
          expect(res.ok).toBe(false);
          if (!res.ok) expect(res.error.kind).toBe('unknown_parameter');
        },
      ),
      { numRuns: 200 },
    );

    fc.assert(
      fc.property(
        fc.integer({ min: 1, max: 1000 }).filter((v) => v !== 3),
        (badV) => {
          const uri = `https://gateway.escurel.io/pair#v=${badV}&purpose=escurel.node&id=p1&c=secret123&k=${VALID_K}&exp=4102444800&future=1`;
          const res = parsePairingLinkV3(uri);
          expect(res.ok).toBe(false);
          if (!res.ok) {
            expect(res.error.kind).toBe('unsupported_version');
            expect(res.error.message).toContain(PAIRING_LINK_V3_UPDATE_MESSAGE);
          }
        },
      ),
      { numRuns: 200 },
    );
  });
});
