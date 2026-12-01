const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    for ([_][]const u8{ "first", "second", "third" }) |name| {
        b.installArtifact(b.addExecutable(.{
            .name = name,
            .use_llvm = true,
            .root_module = b.createModule(.{
                .root_source_file = b.path("src/main.zig"),
                .target = target,
                .optimize = .Debug,
                .strip = true,
            }),
        }));
    }
}
