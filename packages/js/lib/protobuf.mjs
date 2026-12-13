// The protocol buffer and gRPC-web wire formats the Remote Execution API uses,
// limited to what its unary and server-streaming calls need.
import { StruoError } from "./error.mjs";

const encoder = new TextEncoder();
const decoder = new TextDecoder();

function varint(value, out) {
  let rest = BigInt.asUintN(64, BigInt(value));
  while (rest > 127n) {
    out.push(Number(rest & 127n) | 128);
    rest >>= 7n;
  }
  out.push(Number(rest));
}

/**
 * Encode `[field, value]` pairs in order. Numbers and booleans are varints;
 * strings and byte arrays, including encoded messages, are length-delimited.
 * Default values are omitted, as proto3 does.
 */
export function encode(fields) {
  const parts = [];
  let length = 0;
  const push = (part) => {
    parts.push(part);
    length += part.length;
  };
  for (const [field, value] of fields) {
    if (value == null || value === false || value === 0 || value === "") continue;
    const head = [];
    if (typeof value === "number" || typeof value === "boolean") {
      varint(field * 8, head);
      varint(Number(value), head);
      push(Uint8Array.from(head));
      continue;
    }
    const bytes = typeof value === "string" ? encoder.encode(value) : value;
    varint(field * 8 + 2, head);
    varint(bytes.length, head);
    push(Uint8Array.from(head));
    push(bytes);
  }
  return concat(parts, length);
}

/** Decode a message into a map from field number to its values in order. */
export function decode(bytes) {
  const fields = new Map();
  let offset = 0;
  // Varints are read as signed 64-bit integers, so a negative int32 such
  // as an exit code comes back negative.
  const read = () => {
    let value = 0n;
    let shift = 0n;
    let byte;
    do {
      if (offset >= bytes.length) throw new StruoError("Truncated protocol buffer message");
      byte = bytes[offset++];
      value |= BigInt(byte & 127) << shift;
      shift += 7n;
    } while (byte & 128);
    return Number(BigInt.asIntN(64, value));
  };
  while (offset < bytes.length) {
    const key = read();
    const field = Math.floor(key / 8);
    let value;
    switch (key % 8) {
      case 0: value = read(); break;
      case 1: offset += 8; continue;
      case 2: {
        const length = read();
        if (offset + length > bytes.length) throw new StruoError("Truncated protocol buffer message");
        value = bytes.subarray(offset, offset + length);
        offset += length;
        break;
      }
      case 5: offset += 4; continue;
      default: throw new StruoError("Malformed protocol buffer message");
    }
    if (!fields.has(field)) fields.set(field, []);
    fields.get(field).push(value);
  }
  return fields;
}

export const first = (fields, field) => fields.get(field)?.[0];
export const all = (fields, field) => fields.get(field) ?? [];
export const text = (bytes) => (bytes ? decoder.decode(bytes) : "");

export function concat(parts, length = parts.reduce((sum, part) => sum + part.length, 0)) {
  const out = new Uint8Array(length);
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}

/** Frame messages as gRPC-web data frames, followed by an optional trailer frame. */
export function frame(messages, trailers) {
  const frames = messages.map((message) => frameOf(0, message));
  if (trailers) {
    const block = Object.entries(trailers).map(([name, value]) => `${name}:${value}\r\n`).join("");
    frames.push(frameOf(128, encoder.encode(block)));
  }
  return concat(frames);
}

function frameOf(flag, payload) {
  const out = new Uint8Array(5 + payload.length);
  out[0] = flag;
  new DataView(out.buffer).setUint32(1, payload.length);
  out.set(payload, 5);
  return out;
}

/** Split a gRPC-web body into its data messages and trailers. */
export function unframe(body) {
  const messages = [];
  const trailers = {};
  let offset = 0;
  while (offset + 5 <= body.length) {
    const flag = body[offset];
    const length = new DataView(body.buffer, body.byteOffset + offset + 1, 4).getUint32(0);
    const payload = body.subarray(offset + 5, offset + 5 + length);
    if (payload.length !== length) throw new StruoError("Truncated gRPC-web response");
    offset += 5 + length;
    if (flag & 128) {
      for (const line of decoder.decode(payload).split("\r\n")) {
        const split = line.indexOf(":");
        if (split > 0) trailers[line.slice(0, split).trim().toLowerCase()] = line.slice(split + 1).trim();
      }
    } else {
      messages.push(payload);
    }
  }
  return { messages, trailers };
}

export const GRPC_WEB_HEADERS = {
  "content-type": "application/grpc-web+proto",
  "x-grpc-web": "1",
};
