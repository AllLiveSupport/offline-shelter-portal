// WebCrypto PBKDF2-SHA256 + AES-256-GCM (.sgvault v1 format: "SGV1" + salt[16] + iv[12] + ciphertext)

export const VAULT_MAGIC = new Uint8Array([0x53, 0x47, 0x56, 0x31]); // SGV1
const PBKDF2_ITERS = 150000;

export async function deriveVaultKey(passphrase: string, salt: Uint8Array): Promise<CryptoKey> {
  const enc = new TextEncoder();
  const baseKey = await crypto.subtle.importKey('raw', enc.encode(passphrase), 'PBKDF2', false, ['deriveKey']);
  return crypto.subtle.deriveKey(
    {
      name: 'PBKDF2',
      salt: salt.buffer.slice(salt.byteOffset, salt.byteOffset + salt.byteLength) as ArrayBuffer,
      iterations: PBKDF2_ITERS,
      hash: 'SHA-256',
    },
    baseKey,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt'],
  );
}

export async function encryptVaultBytes(
  rawBytes: Uint8Array,
  metaName: string,
  metaMime: string,
  passphrase: string,
): Promise<Uint8Array> {
  const salt = crypto.getRandomValues(new Uint8Array(16));
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const key = await deriveVaultKey(passphrase, salt);
  const nameBytes = new TextEncoder().encode(
    JSON.stringify({ name: metaName, mime: metaMime || 'application/octet-stream' }),
  );
  const payload = new Uint8Array(4 + nameBytes.length + rawBytes.length);
  new DataView(payload.buffer).setUint32(0, nameBytes.length, false);
  payload.set(nameBytes, 4);
  payload.set(rawBytes, 4 + nameBytes.length);
  const cipher = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, payload));
  const out = new Uint8Array(VAULT_MAGIC.length + salt.length + iv.length + cipher.length);
  out.set(VAULT_MAGIC, 0);
  out.set(salt, 4);
  out.set(iv, 20);
  out.set(cipher, 32);
  return out;
}

export async function encryptVaultBlob(
  rawBytes: Uint8Array,
  metaName: string,
  metaMime: string,
  passphrase: string,
): Promise<Blob> {
  const out = await encryptVaultBytes(rawBytes, metaName, metaMime, passphrase);
  return new Blob([out.buffer as ArrayBuffer], { type: 'application/octet-stream' });
}

export async function decryptVaultBlob(
  buf: ArrayBuffer,
  passphrase: string,
): Promise<{ name: string; mime: string; bytes: Uint8Array }> {
  const u8 = new Uint8Array(buf);
  if (u8.length < 36 || u8[0] !== 0x53 || u8[1] !== 0x47 || u8[2] !== 0x56 || u8[3] !== 0x31) {
    throw new Error('INVALID_FORMAT');
  }
  const salt = u8.slice(4, 20);
  const iv = u8.slice(20, 32);
  const cipher = u8.slice(32);
  const key = await deriveVaultKey(passphrase, salt);
  const plainBuf = await crypto.subtle.decrypt({ name: 'AES-GCM', iv }, key, cipher);
  const plain = new Uint8Array(plainBuf);
  const metaLen = new DataView(plain.buffer).getUint32(0, false);
  if (4 + metaLen > plain.length) throw new Error('CORRUPT_HEADER');
  const meta = JSON.parse(new TextDecoder().decode(plain.slice(4, 4 + metaLen)));
  return {
    name: String(meta.name || 'decrypted.bin'),
    mime: String(meta.mime || 'application/octet-stream'),
    bytes: plain.slice(4 + metaLen),
  };
}

export function bytesToBase64(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i += 1) {
    bin += String.fromCharCode(bytes[i]);
  }
  return btoa(bin);
}

export function base64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64.trim());
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

