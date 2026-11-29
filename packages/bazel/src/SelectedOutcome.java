package dev.struo.bazel;

import static java.nio.file.StandardCopyOption.ATOMIC_MOVE;
import static java.nio.file.StandardOpenOption.CREATE_NEW;
import static java.nio.file.StandardOpenOption.WRITE;

import com.google.common.eventbus.Subscribe;
import com.google.devtools.build.lib.actions.Artifact;
import com.google.devtools.build.lib.analysis.ConfiguredTargetValue;
import com.google.devtools.build.lib.analysis.FileProvider;
import com.google.devtools.build.lib.analysis.OutputGroupInfo;
import com.google.devtools.build.lib.buildtool.buildevent.BuildCompleteEvent;
import com.google.devtools.build.lib.runtime.CommandCompleteEvent;
import com.google.devtools.build.lib.skyframe.ConfiguredTargetKey;
import com.google.devtools.build.lib.skyframe.SkyframeExecutor;
import com.google.devtools.build.lib.util.StringEncoding;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.stream.JsonWriter;
import java.io.FilterOutputStream;
import java.io.IOException;
import java.io.OutputStreamWriter;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.ConcurrentSkipListMap;

final class SelectedOutcome {
  private final Path destination;
  private final ConcurrentSkipListMap<String, String> pending = new ConcurrentSkipListMap<>();
  private SkyframeExecutor executor;
  private String projectionError;

  static final class PendingRepositoryException extends IOException {
    private static final long serialVersionUID = 1L;

    PendingRepositoryException(String message) {
      super(message);
    }
  }

  private static final class ProjectionLimitException extends IOException {
    private static final long serialVersionUID = 1L;
  }

  SelectedOutcome(Path outputBase) throws IOException {
    destination = outputBase.resolve("struo-outcome.json");
    Files.deleteIfExists(destination);
    Files.deleteIfExists(outputBase.resolve("struo-configured-outputs.json"));
    Files.deleteIfExists(outputBase.resolve("struo-configured-outputs.tmp"));
  }

  void captureConfiguredOutputs(SkyframeExecutor executor) {
    this.executor = executor;
  }

  void pending(String canonicalName, String producer) {
    pending.put(canonicalName, producer);
  }

  @Subscribe
  public void buildComplete(BuildCompleteEvent event) {
    var build = event.getResult();
    var targets = build.getActualTargets();
    if (executor == null || !build.getSuccess() || targets == null || targets.size() != 1) return;
    var target = targets.iterator().next();
    var owner = ConfiguredTargetKey.fromConfiguredTarget(target);
    // A bare-label cquery also sees non-top-level configurations of the requested label.
    for (var entry : executor.getEvaluator().getDoneValues().entrySet()) {
      if (entry.getKey() instanceof ConfiguredTargetKey configured
          && configured.getLabel().equals(target.getOriginalLabel())
          && entry.getValue() instanceof ConfiguredTargetValue value
          && !ConfiguredTargetKey.fromConfiguredTarget(value.getConfiguredTarget()).equals(owner)) return;
    }
    var destination = this.destination.resolveSibling("struo-configured-outputs.json");
    var temporary = destination.resolveSibling("struo-configured-outputs.tmp");
    try (var writer = new JsonWriter(new OutputStreamWriter(new FilterOutputStream(Files.newOutputStream(temporary, CREATE_NEW, WRITE)) {
      private int remaining = 8 * 1024 * 1024;

      @Override
      public void write(byte[] bytes, int offset, int length) throws IOException {
        if (length > remaining) throw new ProjectionLimitException();
        remaining -= length;
        out.write(bytes, offset, length);
      }

      @Override
      public void write(int value) throws IOException {
        write(new byte[] {(byte) value}, 0, 1);
      }
    }, StandardCharsets.UTF_8))) {
      writer.beginObject();
      writer.name(StringEncoding.internalToUnicode(target.getOriginalLabel().getCanonicalForm()));
      writer.beginArray();
      var files = target.getProvider(FileProvider.class);
      if (files != null) {
        for (Artifact file : files.getFilesToBuild().toList()) writer.value(file.getExecPathString());
      }
      var groups = OutputGroupInfo.get(target);
      if (groups != null) {
        for (String group : new String[] {OutputGroupInfo.HIDDEN_TOP_LEVEL, OutputGroupInfo.VALIDATION}) {
          for (Artifact file : groups.getOutputGroup(group).toList()) writer.value(file.getExecPathString());
        }
      }
      writer.endArray();
      writer.endObject();
    } catch (ProjectionLimitException limit) {
      return;
    } catch (IOException error) {
      projectionError = error.getMessage();
      return;
    }
    try {
      Files.move(temporary, destination, ATOMIC_MOVE);
    } catch (IOException error) {
      projectionError = error.getMessage();
    }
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
    result.addProperty("configured_outputs_version", 1);
    if (code == 0 && projectionError != null) result.addProperty("projection_error", projectionError);
    try {
      Files.createDirectories(destination.getParent());
      Files.writeString(destination, result.toString());
    } catch (IOException error) {
      throw new UncheckedIOException(error);
    }
  }
}
