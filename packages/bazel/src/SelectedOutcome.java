package dev.struo.bazel;

import com.google.common.eventbus.Subscribe;
import com.google.devtools.build.lib.runtime.CommandCompleteEvent;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.ConcurrentSkipListMap;

final class SelectedOutcome {
  private final Path destination;
  private final ConcurrentSkipListMap<String, String> pending = new ConcurrentSkipListMap<>();

  static final class PendingRepositoryException extends IOException {
    private static final long serialVersionUID = 1L;

    PendingRepositoryException(String message) {
      super(message);
    }
  }

  SelectedOutcome(Path outputBase) throws IOException {
    destination = outputBase.resolve("struo-outcome.json");
    Files.deleteIfExists(destination);
  }

  void pending(String canonicalName, String producer) {
    pending.put(canonicalName, producer);
  }

  @Subscribe
  public void complete(CommandCompleteEvent event) {
    int code = event.getExitCode().getExitCode().getNumericExitCode();
    var records = new JsonArray();
    for (var entry : pending.entrySet()) {
      var record = new JsonObject();
      record.addProperty("canonical_name", entry.getKey());
      record.addProperty("producer", entry.getValue());
      records.add(record);
    }
    var result = new JsonObject();
    result.addProperty("format", 1);
    result.addProperty("status", code == 0 ? "complete" : "error");
    result.addProperty("exit_code", code);
    result.add("repositories", records);
    try {
      Files.createDirectories(destination.getParent());
      Files.writeString(destination, result.toString());
    } catch (IOException error) {
      throw new UncheckedIOException(error);
    }
  }
}
