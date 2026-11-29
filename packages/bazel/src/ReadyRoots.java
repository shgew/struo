package dev.struo.bazel;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayDeque;

final class ReadyRoots {
  private int entries;

  String admit(Path workspace, String locator) throws IOException {
    Path relative = Path.of(locator);
    if (relative.isAbsolute() || !relative.normalize().equals(relative) || relative.startsWith("..")) {
      throw new IOException("repository root escapes invocation workspace");
    }
    Path root = workspace.resolve(relative).toRealPath();
    if (!root.startsWith(workspace) || !Files.isDirectory(root)) {
      throw new IOException("repository root escapes invocation workspace or is not a directory");
    }
    try (var paths = Files.walk(root)) {
      var iterator = paths.iterator();
      while (iterator.hasNext()) {
        Path path = iterator.next();
        if (++entries > 100_000) throw new IOException("ready repository trees exceed 100000 entries");
        if (Files.isSymbolicLink(path) && !resolveLink(path).startsWith(root)) {
          throw new IOException("repository symlink escapes invocation workspace or admitted repository");
        }
      }
    }
    return root.toString();
  }

  private static Path resolveLink(Path path) throws IOException {
    var pending = new ArrayDeque<Path>();
    path.forEach(pending::addLast);
    Path resolved = path.getRoot();
    int links = 0;
    while (!pending.isEmpty()) {
      Path next = resolved.resolve(pending.removeFirst());
      if (!Files.isSymbolicLink(next)) {
        resolved = next.normalize();
        continue;
      }
      if (++links > 40) throw new IOException("repository symlink chain exceeds 40 links");
      Path target = Files.readSymbolicLink(next);
      if (target.isAbsolute()) resolved = target.getRoot();
      for (int index = target.getNameCount() - 1; index >= 0; index--) {
        pending.addFirst(target.getName(index));
      }
    }
    return resolved;
  }
}
