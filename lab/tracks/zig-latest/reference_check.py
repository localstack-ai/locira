#!/usr/bin/env python3
"""Verify 100% (22/22) of practice and exam harnesses pass inside the built zig-latest image."""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

TRACK_DIR = Path(__file__).resolve().parent

REFERENCES: dict[str, str] = {
    "p1_bounded_stack": """
const std = @import("std");

pub fn BoundedStack(comptime T: type, comptime cap: usize) type {
    return struct {
        buf: [cap]T = undefined,
        count: usize = 0,

        pub fn init() @This() {
            return .{};
        }
        pub fn push(self: *@This(), val: T) error{Overflow}!void {
            if (self.count >= cap) return error.Overflow;
            self.buf[self.count] = val;
            self.count += 1;
        }
        pub fn pop(self: *@This()) ?T {
            if (self.count == 0) return null;
            self.count -= 1;
            return self.buf[self.count];
        }
        pub fn peek(self: *const @This()) ?T {
            if (self.count == 0) return null;
            return self.buf[self.count - 1];
        }
        pub fn len(self: *const @This()) usize {
            return self.count;
        }
        pub fn isFull(self: *const @This()) bool {
            return self.count >= cap;
        }
    };
}
""",
    "p2_unmanaged_dedup": """
const std = @import("std");

pub fn dedupPreserveOrder(allocator: std.mem.Allocator, items: []const i64) ![]i64 {
    var seen: std.AutoHashMapUnmanaged(i64, void) = .empty;
    defer seen.deinit(allocator);
    var out: std.ArrayList(i64) = .empty;
    errdefer out.deinit(allocator);

    for (items) |v| {
        const gop = try seen.getOrPut(allocator, v);
        if (!gop.found_existing) {
            try out.append(allocator, v);
        }
    }
    return out.toOwnedSlice(allocator);
}
""",
    "p3_custom_fmt_point": """
const std = @import("std");

pub const Point2D = struct {
    x: i32,
    y: i32,

    pub fn format(self: Point2D, writer: *std.Io.Writer) std.Io.Writer.Error!void {
        try writer.print("({d}, {d})", .{ self.x, self.y });
    }
};
""",
    "p4_errdefer_pair": """
const std = @import("std");

pub const PairBuffers = struct {
    a: []u8,
    b: []u8,

    pub fn init(allocator: std.mem.Allocator, len: usize, fill_a: u8, fill_b: u8) !PairBuffers {
        const a = try allocator.alloc(u8, len);
        errdefer allocator.free(a);
        const b = try allocator.alloc(u8, len);
        @memset(a, fill_a);
        @memset(b, fill_b);
        return .{ .a = a, .b = b };
    }

    pub fn deinit(self: *PairBuffers, allocator: std.mem.Allocator) void {
        allocator.free(self.a);
        allocator.free(self.b);
    }
};
""",
    "p5_comptime_field_sum": """
pub fn sumIntFields(s: anytype) i64 {
    const info = @typeInfo(@TypeOf(s)).@"struct";
    var total: i64 = 0;
    inline for (info.field_names, info.field_types) |fname, ftype| {
        switch (@typeInfo(ftype)) {
            .int, .comptime_int => total += @as(i64, @intCast(@field(s, fname))),
            else => {},
        }
    }
    return total;
}
""",
    "p6_json_config": """
const std = @import("std");

pub const ServerConfig = struct {
    host: []u8,
    port: u16,
    tls: bool,

    pub fn deinit(self: *ServerConfig, allocator: std.mem.Allocator) void {
        allocator.free(self.host);
    }
};

pub fn parseServerConfig(allocator: std.mem.Allocator, raw_json: []const u8) !ServerConfig {
    const Raw = struct { host: []const u8, port: u16, tls: bool };
    const parsed = try std.json.parseFromSlice(Raw, allocator, raw_json, .{});
    defer parsed.deinit();
    const host_copy = try allocator.dupe(u8, parsed.value.host);
    return .{
        .host = host_copy,
        .port = parsed.value.port,
        .tls = parsed.value.tls,
    };
}
""",
    "p7_packed_flags": """
const std = @import("std");

pub const PacketHeader = packed struct(u16) {
    version: u4,
    kind: u4,
    flags: u8,
};

pub fn encodeHeader(h: PacketHeader) [2]u8 {
    var out: [2]u8 = undefined;
    std.mem.writeInt(u16, &out, @bitCast(h), .big);
    return out;
}

pub fn decodeHeader(bytes: [2]u8) PacketHeader {
    return @bitCast(std.mem.readInt(u16, &bytes, .big));
}
""",
    "p8_labeled_rle": """
const std = @import("std");

pub fn rleEncode(allocator: std.mem.Allocator, data: []const u8) ![]u8 {
    var out: std.ArrayList(u8) = .empty;
    errdefer out.deinit(allocator);
    if (data.len == 0) return out.toOwnedSlice(allocator);

    var cur = data[0];
    var run: u8 = 1;
    for (data[1..]) |b| {
        if (b == cur and run < 255) {
            run += 1;
        } else {
            try out.append(allocator, run);
            try out.append(allocator, cur);
            cur = b;
            run = 1;
        }
    }
    try out.append(allocator, run);
    try out.append(allocator, cur);
    return out.toOwnedSlice(allocator);
}

pub fn rleDecode(allocator: std.mem.Allocator, encoded: []const u8) ![]u8 {
    if (encoded.len % 2 != 0) return error.InvalidInput;
    var out: std.ArrayList(u8) = .empty;
    errdefer out.deinit(allocator);
    var i: usize = 0;
    while (i < encoded.len) : (i += 2) {
        const cnt = encoded[i];
        if (cnt == 0) return error.InvalidInput;
        try out.appendNTimes(allocator, encoded[i + 1], cnt);
    }
    return out.toOwnedSlice(allocator);
}
""",
    "p9_simd_threshold": """
pub fn countAboveThreshold(data: []const f32, thresh: f32) usize {
    var count: usize = 0;
    var i: usize = 0;
    const tvec: @Vector(8, f32) = @splat(thresh);
    const ones: @Vector(8, u32) = @splat(1);
    const zeros: @Vector(8, u32) = @splat(0);
    while (i + 8 <= data.len) : (i += 8) {
        const v: @Vector(8, f32) = data[i..][0..8].*;
        const masked = @select(u32, v > tvec, ones, zeros);
        count += @reduce(.Add, masked);
    }
    while (i < data.len) : (i += 1) {
        if (data[i] > thresh) count += 1;
    }
    return count;
}
""",
    "p10_string_intern": """
const std = @import("std");

pub const StringPool = struct {
    map: std.StringHashMapUnmanaged(u32) = .empty,
    list: std.ArrayList([]u8) = .empty,

    pub fn init() StringPool {
        return .{};
    }

    pub fn deinit(self: *StringPool, allocator: std.mem.Allocator) void {
        for (self.list.items) |s| allocator.free(s);
        self.list.deinit(allocator);
        self.map.deinit(allocator);
    }

    pub fn intern(self: *StringPool, allocator: std.mem.Allocator, s: []const u8) !u32 {
        if (self.map.get(s)) |id| return id;
        const copy = try allocator.dupe(u8, s);
        errdefer allocator.free(copy);
        const id: u32 = @intCast(self.list.items.len);
        try self.list.append(allocator, copy);
        errdefer _ = self.list.pop();
        try self.map.put(allocator, copy, id);
        return id;
    }

    pub fn get(self: *const StringPool, id: u32) ?[]const u8 {
        if (id >= self.list.items.len) return null;
        return self.list.items[id];
    }
};
""",
    "t1_ring_format": """
const std = @import("std");

pub fn RingBuffer(comptime T: type, comptime cap: usize) type {
    return struct {
        buf: [cap]T = undefined,
        head: usize = 0,
        count: usize = 0,

        pub fn init() @This() {
            return .{};
        }
        pub fn len(self: *const @This()) usize {
            return self.count;
        }
        pub fn push(self: *@This(), val: T) void {
            if (cap == 0) return;
            if (self.count < cap) {
                const idx = (self.head + self.count) % cap;
                self.buf[idx] = val;
                self.count += 1;
            } else {
                self.buf[self.head] = val;
                self.head = (self.head + 1) % cap;
            }
        }
        pub fn pop(self: *@This()) ?T {
            if (self.count == 0) return null;
            const v = self.buf[self.head];
            self.head = (self.head + 1) % cap;
            self.count -= 1;
            return v;
        }
        pub fn format(self: @This(), writer: *std.Io.Writer) std.Io.Writer.Error!void {
            try writer.writeByte('[');
            var i: usize = 0;
            while (i < self.count) : (i += 1) {
                if (i > 0) try writer.writeAll(", ");
                const idx = (self.head + i) % cap;
                try writer.print("{any}", .{self.buf[idx]});
            }
            try writer.writeByte(']');
        }
    };
}
""",
    "t1_word_freq": """
const std = @import("std");

pub const WordCount = struct {
    word: []u8,
    count: usize,
};

pub fn freeWordCounts(allocator: std.mem.Allocator, items: []WordCount) void {
    for (items) |it| allocator.free(it.word);
    allocator.free(items);
}

pub fn topKWords(allocator: std.mem.Allocator, text: []const u8, k: usize) ![]WordCount {
    var counts: std.StringHashMapUnmanaged(usize) = .empty;
    defer {
        var it = counts.keyIterator();
        while (it.next()) |kp| allocator.free(kp.*);
        counts.deinit(allocator);
    }

    var buf: std.ArrayList(u8) = .empty;
    defer buf.deinit(allocator);

    var i: usize = 0;
    while (i <= text.len) : (i += 1) {
        const is_word = i < text.len and std.ascii.isAlphanumeric(text[i]);
        if (is_word) {
            try buf.append(allocator, std.ascii.toLower(text[i]));
        } else if (buf.items.len > 0) {
            if (counts.getPtr(buf.items)) |ptr| {
                ptr.* += 1;
            } else {
                const owned = try allocator.dupe(u8, buf.items);
                errdefer allocator.free(owned);
                try counts.put(allocator, owned, 1);
            }
            buf.clearRetainingCapacity();
        }
    }

    var all: std.ArrayList(WordCount) = .empty;
    errdefer {
        for (all.items) |it| allocator.free(it.word);
        all.deinit(allocator);
    }
    var mit = counts.iterator();
    while (mit.next()) |entry| {
        const w = try allocator.dupe(u8, entry.key_ptr.*);
        errdefer allocator.free(w);
        try all.append(allocator, .{ .word = w, .count = entry.value_ptr.* });
    }

    std.mem.sort(WordCount, all.items, {}, struct {
        fn less(_: void, a: WordCount, b: WordCount) bool {
            if (a.count != b.count) return a.count > b.count;
            return std.mem.order(u8, a.word, b.word) == .lt;
        }
    }.less);

    const keep = @min(k, all.items.len);
    for (all.items[keep..]) |it| allocator.free(it.word);
    all.shrinkAndFree(allocator, keep);
    return all.toOwnedSlice(allocator);
}
""",
    "t1_json_transform": """
const std = @import("std");

pub fn summarizeActiveUsers(allocator: std.mem.Allocator, raw_json: []const u8) ![]u8 {
    const User = struct { name: []const u8, active: bool, score: i64 };
    const Root = struct { users: []const User };
    const parsed = try std.json.parseFromSlice(Root, allocator, raw_json, .{ .ignore_unknown_fields = true });
    defer parsed.deinit();

    var active_count: usize = 0;
    var total_score: i64 = 0;
    for (parsed.value.users) |u| {
        if (u.active) {
            active_count += 1;
            total_score += u.score;
        }
    }
    return std.fmt.allocPrint(allocator, "{{\\"active_count\\":{d},\\"total_score\\":{d}}}", .{ active_count, total_score });
}
""",
    "t1_csv_writer": """
const std = @import("std");

pub fn encodeCsvRow(allocator: std.mem.Allocator, fields: []const []const u8) ![]u8 {
    var out: std.ArrayList(u8) = .empty;
    errdefer out.deinit(allocator);

    for (fields, 0..) |f, idx| {
        if (idx > 0) try out.append(allocator, ',');
        var needs_quote = false;
        for (f) |ch| {
            if (ch == ',' or ch == '"' or ch == '\\n' or ch == '\\r') {
                needs_quote = true;
                break;
            }
        }
        if (!needs_quote) {
            try out.appendSlice(allocator, f);
        } else {
            try out.append(allocator, '"');
            for (f) |ch| {
                if (ch == '"') try out.append(allocator, '"');
                try out.append(allocator, ch);
            }
            try out.append(allocator, '"');
        }
    }
    return out.toOwnedSlice(allocator);
}
""",
    "t2_comptime_soa": """
const std = @import("std");

pub fn SoA(comptime T: type) type {
    const info = @typeInfo(T).@"struct";
    comptime var field_types: [info.field_types.len]type = undefined;
    comptime var field_attrs: [info.field_types.len]std.lang.Type.Struct.FieldAttributes = undefined;
    inline for (info.field_types, 0..) |ft, i| {
        const ListT = std.ArrayList(ft);
        const default_val: ListT = .empty;
        field_types[i] = ListT;
        field_attrs[i] = .{ .default_value_ptr = @ptrCast(&default_val) };
    }
    const Arrays = @Struct(.auto, null, info.field_names, &field_types, &field_attrs);

    return struct {
        arrays: Arrays = .{},
        count: usize = 0,

        pub fn init() @This() {
            return .{};
        }

        pub fn deinit(self: *@This(), allocator: std.mem.Allocator) void {
            inline for (info.field_names) |fname| {
                @field(self.arrays, fname).deinit(allocator);
            }
        }

        pub fn append(self: *@This(), allocator: std.mem.Allocator, item: T) !void {
            var done: usize = 0;
            errdefer {
                inline for (info.field_names, 0..) |fname, idx| {
                    if (idx < done) _ = @field(self.arrays, fname).pop();
                }
            }
            inline for (info.field_names) |fname| {
                try @field(self.arrays, fname).append(allocator, @field(item, fname));
                done += 1;
            }
            self.count += 1;
        }

        pub fn get(self: *const @This(), idx: usize) T {
            var out: T = undefined;
            inline for (info.field_names) |fname| {
                @field(out, fname) = @field(self.arrays, fname).items[idx];
            }
            return out;
        }

        pub fn len(self: *const @This()) usize {
            return self.count;
        }
    };
}
""",
    "t2_errdefer_graph": """
const std = @import("std");

pub const Edge = struct { from: usize, to: usize };

pub const AdjGraph = struct {
    lists: [][]usize,

    pub fn initEdges(allocator: std.mem.Allocator, num_nodes: usize, edges: []const Edge) !AdjGraph {
        for (edges) |e| {
            if (e.from >= num_nodes or e.to >= num_nodes) return error.InvalidNode;
        }
        const counts = try allocator.alloc(usize, num_nodes);
        defer allocator.free(counts);
        @memset(counts, 0);
        for (edges) |e| counts[e.from] += 1;

        const lists = try allocator.alloc([]usize, num_nodes);
        errdefer allocator.free(lists);

        var allocated: usize = 0;
        errdefer {
            for (lists[0..allocated]) |sl| allocator.free(sl);
        }
        for (0..num_nodes) |i| {
            lists[i] = try allocator.alloc(usize, counts[i]);
            allocated += 1;
        }

        const cursors = try allocator.alloc(usize, num_nodes);
        defer allocator.free(cursors);
        @memset(cursors, 0);
        for (edges) |e| {
            lists[e.from][cursors[e.from]] = e.to;
            cursors[e.from] += 1;
        }
        return .{ .lists = lists };
    }

    pub fn neighbors(self: *const AdjGraph, node: usize) []const usize {
        return self.lists[node];
    }

    pub fn deinit(self: *AdjGraph, allocator: std.mem.Allocator) void {
        for (self.lists) |sl| allocator.free(sl);
        allocator.free(self.lists);
    }
};
""",
    "t2_packed_protocol": """
const std = @import("std");

pub const FrameMeta = packed struct(u8) { kind: u4, flags: u4 };
pub const DecodedFrame = struct { seq: u16, meta: FrameMeta, payload: []const u8 };

pub fn encodeFrame(allocator: std.mem.Allocator, seq: u16, meta: FrameMeta, payload: []const u8) ![]u8 {
    if (payload.len > std.math.maxInt(u16)) return error.InvalidFrame;
    const total = 5 + payload.len + 4;
    const buf = try allocator.alloc(u8, total);
    std.mem.writeInt(u16, buf[0..2], seq, .big);
    buf[2] = @bitCast(meta);
    std.mem.writeInt(u16, buf[3..5], @intCast(payload.len), .big);
    @memcpy(buf[5 .. 5 + payload.len], payload);
    const crc = std.hash.Crc32.hash(buf[0 .. 5 + payload.len]);
    std.mem.writeInt(u32, buf[5 + payload.len ..][0..4], crc, .big);
    return buf;
}

pub fn decodeFrame(frame: []const u8) error{ InvalidFrame, BadChecksum }!DecodedFrame {
    if (frame.len < 9) return error.InvalidFrame;
    const seq = std.mem.readInt(u16, frame[0..2], .big);
    const meta: FrameMeta = @bitCast(frame[2]);
    const plen = std.mem.readInt(u16, frame[3..5], .big);
    if (frame.len != 5 + @as(usize, plen) + 4) return error.InvalidFrame;
    const expected_crc = std.mem.readInt(u32, frame[5 + plen ..][0..4], .big);
    const actual_crc = std.hash.Crc32.hash(frame[0 .. 5 + plen]);
    if (expected_crc != actual_crc) return error.BadChecksum;
    return .{
        .seq = seq,
        .meta = meta,
        .payload = frame[5 .. 5 + plen],
    };
}
""",
    "t2_labeled_lexer": """
const std = @import("std");

pub const TokenKind = enum { number, ident, plus, minus, star, slash, lparen, rparen };
pub const Token = struct { kind: TokenKind, lexeme: []const u8 };

pub fn tokenize(allocator: std.mem.Allocator, src: []const u8) ![]Token {
    var out: std.ArrayList(Token) = .empty;
    errdefer out.deinit(allocator);

    var i: usize = 0;
    const State = enum { start, comment, ident, number };
    sw: switch (State.start) {
        .start => {
            if (i >= src.len) return out.toOwnedSlice(allocator);
            switch (src[i]) {
                ' ', '\\t', '\\r', '\\n' => {
                    i += 1;
                    continue :sw .start;
                },
                '#' => {
                    i += 1;
                    continue :sw .comment;
                },
                '+' => { try out.append(allocator, .{ .kind = .plus, .lexeme = src[i .. i + 1] }); i += 1; continue :sw .start; },
                '-' => { try out.append(allocator, .{ .kind = .minus, .lexeme = src[i .. i + 1] }); i += 1; continue :sw .start; },
                '*' => { try out.append(allocator, .{ .kind = .star, .lexeme = src[i .. i + 1] }); i += 1; continue :sw .start; },
                '/' => { try out.append(allocator, .{ .kind = .slash, .lexeme = src[i .. i + 1] }); i += 1; continue :sw .start; },
                '(' => { try out.append(allocator, .{ .kind = .lparen, .lexeme = src[i .. i + 1] }); i += 1; continue :sw .start; },
                ')' => { try out.append(allocator, .{ .kind = .rparen, .lexeme = src[i .. i + 1] }); i += 1; continue :sw .start; },
                '0'...'9' => continue :sw .number,
                'a'...'z', 'A'...'Z', '_' => continue :sw .ident,
                else => return error.UnexpectedChar,
            }
        },
        .comment => {
            while (i < src.len and src[i] != '\\n') : (i += 1) {}
            continue :sw .start;
        },
        .ident => {
            const start = i;
            while (i < src.len and (std.ascii.isAlphanumeric(src[i]) or src[i] == '_')) : (i += 1) {}
            try out.append(allocator, .{ .kind = .ident, .lexeme = src[start..i] });
            continue :sw .start;
        },
        .number => {
            const start = i;
            while (i < src.len and std.ascii.isDigit(src[i])) : (i += 1) {}
            if (i + 1 < src.len and src[i] == '.' and std.ascii.isDigit(src[i + 1])) {
                i += 1;
                while (i < src.len and std.ascii.isDigit(src[i])) : (i += 1) {}
            }
            try out.append(allocator, .{ .kind = .number, .lexeme = src[start..i] });
            continue :sw .start;
        },
    }
}
""",
    "t3_simd_dot_norm": """
const std = @import("std");

pub fn dotProduct(a: []const f32, b: []const f32) error{LengthMismatch}!f64 {
    if (a.len != b.len) return error.LengthMismatch;
    var acc: @Vector(8, f64) = @splat(0.0);
    var i: usize = 0;
    while (i + 8 <= a.len) : (i += 8) {
        const va: @Vector(8, f64) = @floatCast(@as(@Vector(8, f32), a[i..][0..8].*));
        const vb: @Vector(8, f64) = @floatCast(@as(@Vector(8, f32), b[i..][0..8].*));
        acc += va * vb;
    }
    var sum: f64 = @reduce(.Add, acc);
    while (i < a.len) : (i += 1) {
        sum += @as(f64, a[i]) * @as(f64, b[i]);
    }
    return sum;
}

pub fn cosineSimilarity(a: []const f32, b: []const f32) error{ LengthMismatch, ZeroNorm }!f64 {
    const dot = try dotProduct(a, b);
    const na = try dotProduct(a, a);
    const nb = try dotProduct(b, b);
    if (na == 0.0 or nb == 0.0) return error.ZeroNorm;
    return dot / (@sqrt(na) * @sqrt(nb));
}
""",
    "t3_arena_bump": """
const std = @import("std");

pub const FixedBumpAllocator = struct {
    buf: []u8,
    offset: usize = 0,

    pub fn init(buffer: []u8) FixedBumpAllocator {
        return .{ .buf = buffer, .offset = 0 };
    }

    pub fn reset(self: *FixedBumpAllocator) void {
        self.offset = 0;
    }

    pub fn allocator(self: *FixedBumpAllocator) std.mem.Allocator {
        return .{
            .ptr = self,
            .vtable = &.{
                .alloc = alloc,
                .resize = resize,
                .remap = remap,
                .free = free,
            },
        };
    }

    fn alloc(ctx: *anyopaque, len: usize, alignment: std.mem.Alignment, _: usize) ?[*]u8 {
        const self: *FixedBumpAllocator = @ptrCast(@alignCast(ctx));
        const base = @intFromPtr(self.buf.ptr);
        const aligned_addr = alignment.forward(base + self.offset);
        const aligned_off = aligned_addr - base;
        const end = aligned_off + len;
        if (end > self.buf.len) return null;
        self.offset = end;
        return self.buf[aligned_off..end].ptr;
    }

    fn resize(ctx: *anyopaque, memory: []u8, _: std.mem.Alignment, new_len: usize, _: usize) bool {
        const self: *FixedBumpAllocator = @ptrCast(@alignCast(ctx));
        const base = @intFromPtr(self.buf.ptr);
        const mem_end = @intFromPtr(memory.ptr) + memory.len;
        if (mem_end == base + self.offset) {
            const mem_start_off = @intFromPtr(memory.ptr) - base;
            if (mem_start_off + new_len <= self.buf.len) {
                self.offset = mem_start_off + new_len;
                return true;
            }
        }
        return new_len <= memory.len;
    }

    fn remap(ctx: *anyopaque, memory: []u8, alignment: std.mem.Alignment, new_len: usize, ret_addr: usize) ?[*]u8 {
        return if (resize(ctx, memory, alignment, new_len, ret_addr)) memory.ptr else null;
    }

    fn free(_: *anyopaque, _: []u8, _: std.mem.Alignment, _: usize) void {}
};
""",
    "t3_comptime_printf": """
const std = @import("std");

pub fn countPlaceholders(comptime fmt: []const u8) usize {
    var count: usize = 0;
    var i: usize = 0;
    while (i < fmt.len) {
        if (fmt[i] == '{') {
            if (i + 1 < fmt.len and fmt[i + 1] == '{') {
                i += 2;
            } else if (i + 1 < fmt.len and fmt[i + 1] == '}') {
                count += 1;
                i += 2;
            } else {
                @compileError("Invalid placeholder in format string");
            }
        } else if (fmt[i] == '}') {
            if (i + 1 < fmt.len and fmt[i + 1] == '}') {
                i += 2;
            } else {
                @compileError("Unescaped closing brace");
            }
        } else {
            i += 1;
        }
    }
    return count;
}

pub fn formatTuple(allocator: std.mem.Allocator, comptime fmt: []const u8, args: anytype) ![]u8 {
    const info = @typeInfo(@TypeOf(args)).@"struct";
    const expected = comptime countPlaceholders(fmt);
    if (info.field_names.len != expected) {
        @compileError("Argument count does not match placeholder count");
    }

    var out: std.ArrayList(u8) = .empty;
    errdefer out.deinit(allocator);

    comptime var arg_idx: usize = 0;
    comptime var i: usize = 0;
    inline while (i < fmt.len) {
        if (fmt[i] == '{') {
            if (i + 1 < fmt.len and fmt[i + 1] == '{') {
                try out.append(allocator, '{');
                i += 2;
            } else {
                const val = @field(args, info.field_names[arg_idx]);
                const chunk = try std.fmt.allocPrint(allocator, "{any}", .{val});
                defer allocator.free(chunk);
                try out.appendSlice(allocator, chunk);
                arg_idx += 1;
                i += 2;
            }
        } else if (fmt[i] == '}') {
            try out.append(allocator, '}');
            i += 2;
        } else {
            const start = i;
            comptime while (i < fmt.len and fmt[i] != '{' and fmt[i] != '}') : (i += 1) {};
            try out.appendSlice(allocator, fmt[start..i]);
        }
    }
    return out.toOwnedSlice(allocator);
}
""",
    "t3_lru_cache": """
const std = @import("std");

pub fn LruCache(comptime K: type, comptime V: type) type {
    return struct {
        const Node = struct {
            key: K,
            val: V,
            prev: ?*Node = null,
            next: ?*Node = null,
        };

        cap: usize,
        map: std.AutoHashMapUnmanaged(K, *Node) = .empty,
        head: ?*Node = null,
        tail: ?*Node = null,

        pub fn init(capacity: usize) @This() {
            return .{ .cap = capacity };
        }

        pub fn deinit(self: *@This(), allocator: std.mem.Allocator) void {
            var cur = self.head;
            while (cur) |n| {
                const nxt = n.next;
                allocator.destroy(n);
                cur = nxt;
            }
            self.map.deinit(allocator);
            self.head = null;
            self.tail = null;
        }

        fn detach(self: *@This(), node: *Node) void {
            if (node.prev) |p| p.next = node.next else self.head = node.next;
            if (node.next) |nx| nx.prev = node.prev else self.tail = node.prev;
            node.prev = null;
            node.next = null;
        }

        fn pushFront(self: *@This(), node: *Node) void {
            node.prev = null;
            node.next = self.head;
            if (self.head) |h| h.prev = node else self.tail = node;
            self.head = node;
        }

        pub fn len(self: *const @This()) usize {
            return self.map.count();
        }

        pub fn get(self: *@This(), key: K) ?V {
            const node = self.map.get(key) orelse return null;
            self.detach(node);
            self.pushFront(node);
            return node.val;
        }

        pub fn put(self: *@This(), allocator: std.mem.Allocator, key: K, val: V) !void {
            if (self.cap == 0) return;
            if (self.map.get(key)) |node| {
                node.val = val;
                self.detach(node);
                self.pushFront(node);
                return;
            }
            if (self.map.count() >= self.cap) {
                if (self.tail) |evict| {
                    self.detach(evict);
                    _ = self.map.remove(evict.key);
                    allocator.destroy(evict);
                }
            }
            const node = try allocator.create(Node);
            errdefer allocator.destroy(node);
            node.* = .{ .key = key, .val = val };
            try self.map.put(allocator, key, node);
            self.pushFront(node);
        }
    };
}
""",
}


def main() -> int:
    practice = json.loads((TRACK_DIR / "practice_tasks.json").read_text(encoding="utf-8"))
    exam = json.loads((TRACK_DIR / "exam_tasks.json").read_text(encoding="utf-8"))
    all_tasks = practice + exam

    payload = {
        "tasks": all_tasks,
        "references": REFERENCES,
    }
    script = """
import json, pathlib, shutil, subprocess, sys
data = json.loads(sys.stdin.read())
passed = 0
for t in data["tasks"]:
    tid = t["id"]
    wd = pathlib.Path("/tmp/refchk_" + tid)
    shutil.rmtree(wd, ignore_errors=True)
    wd.mkdir(parents=True, exist_ok=True)
    (wd / t.get("solution_file", "solution.zig")).write_text(data["references"][tid], encoding="utf-8")
    p = subprocess.run(["python3", "/opt/track/verify.py", "--workdir", str(wd)],
                       input=json.dumps(t), capture_output=True, text=True)
    res = json.loads(p.stdout)
    shutil.rmtree(wd, ignore_errors=True)
    ok = bool(res.get("passed"))
    if ok:
        passed += 1
    print(f"{tid:22s} -> {'PASS' if ok else 'FAIL'} | {res.get('error_summary','')[:140]}")
print(f"TOTAL: {passed}/{len(data['tasks'])}")
raise SystemExit(0 if passed == len(data["tasks"]) else 1)
"""
    p = subprocess.run(
        ["docker", "run", "--rm", "-i", "locira-hermes-lab-zig-latest:latest", "python3", "-c", script],
        input=json.dumps(payload),
        text=True,
    )
    return p.returncode


if __name__ == "__main__":
    raise SystemExit(main())
