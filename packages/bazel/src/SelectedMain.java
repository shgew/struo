package dev.struo.bazel;

import com.google.common.collect.ImmutableList;
import com.google.common.collect.ImmutableMap;
import com.google.devtools.build.lib.analysis.BlazeVersionInfo;
import com.google.devtools.build.lib.bazel.Bazel;
import com.google.devtools.build.lib.bazel.bzlmod.BazelLockFileModule;
import com.google.devtools.build.lib.bazel.bzlmod.ModuleExtensionId;
import com.google.devtools.build.lib.platform.SleepPreventionModule;
import com.google.devtools.build.lib.platform.SystemSuspensionModule;
import com.google.devtools.build.lib.runtime.BlazeModule;
import com.google.devtools.build.lib.runtime.BlazeRuntime;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;

public final class SelectedMain {
  static SelectedGraph selected;
  static SelectedOutcome outcome;
  static ModuleExtensionId extension;

  public static void main(String[] args) {
    try {
      start(args);
    } catch (Exception error) {
      System.err.println("STRUO_SELECTED_GRAPH_INVALID: " + error.getMessage());
      System.exit(2);
    }
  }

  private static void start(String[] args) throws Exception {
    var forwarded = new ArrayList<String>();
    Path input = null;
    Path workspace = null;
    Path install = null;
    Path outputBase = null;
    boolean duplicateOutput = false;
    for (String arg : args) {
      if (arg.startsWith("--output_base=")) {
        duplicateOutput |= outputBase != null;
        outputBase = Path.of(arg.substring(arg.indexOf('=') + 1));
        outcome = new SelectedOutcome(outputBase);
      }
    }
    if (duplicateOutput) throw new IllegalArgumentException("duplicate output base");
    for (String arg : args) {
      if (arg.startsWith("--struo_selected_graph=")) {
        if (input != null) throw new IllegalArgumentException("duplicate selected graph");
        input = Path.of(arg.substring(arg.indexOf('=') + 1));
      } else {
        if (arg.startsWith("--workspace_directory=")) {
          workspace = Path.of(arg.substring(arg.indexOf('=') + 1));
        }
        if (arg.startsWith("--install_base=")) {
          install = Path.of(arg.substring(arg.indexOf('=') + 1));
        }
        for (String forbidden : ImmutableList.of("--package_path", "--override_repository",
            "--inject_repository", "--override_module", "--vendor_dir")) {
          if (arg.equals(forbidden) || arg.startsWith(forbidden + "=")) {
            throw new IllegalArgumentException("selected graph forbids " + forbidden);
          }
        }
        forwarded.add(arg);
      }
    }
    if (forwarded.isEmpty() || !forwarded.getFirst().equals("--batch")
        || input == null || workspace == null || install == null || outputBase == null) {
      throw new IllegalArgumentException("batch analysis requires selected graph, workspace, installation and output base");
    }
    String command = forwarded.stream().filter(arg -> !arg.startsWith("--")).findFirst().orElse("");
    if (!ImmutableList.of("query", "cquery", "aquery", "info", "version", "fetch", "selected-extension").contains(command)) {
      throw new IllegalArgumentException("selected graph permits analysis commands only");
    }
    String version = Files.readString(install.resolve("build-label.txt")).strip();
    if (!version.equals("9.3.3")) {
      throw new IllegalArgumentException("selected graph bridge requires Bazel 9.3.3, found " + version);
    }
    selected = SelectedGraph.read(input, workspace);
    if (command.equals("fetch")) {
      var evaluation = selected.repositoryEvaluation();
      if (evaluation == null
          || !forwarded.contains("--repo=@@" + evaluation.name().getName())
          || forwarded.stream().filter(arg -> arg.startsWith("--repo=")).count() != 1) {
        throw new IllegalArgumentException("repository evaluation requires exactly its declared canonical repository");
      }
    } else if (selected.repositoryEvaluation() != null) {
      throw new IllegalArgumentException("repository evaluation requires an isolated fetch invocation");
    }
    BlazeVersionInfo.setBuildInfo(ImmutableMap.of("Build label", version));
    var modules = ImmutableList.<Class<? extends BlazeModule>>builder();
    for (var module : Bazel.BAZEL_MODULES) {
      if (module != BazelLockFileModule.class && module != SystemSuspensionModule.class
          && module != SleepPreventionModule.class) {
        modules.add(module);
      }
    }
    modules.add(SelectedModule.class);
    BlazeRuntime.main(modules.build(), Bazel.BAZEL_SERVICES, forwarded.toArray(String[]::new));
  }
}
