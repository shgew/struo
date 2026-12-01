package dev.struo.bazel;

import com.google.common.collect.ImmutableList;
import com.google.common.collect.ImmutableMap;
import com.google.devtools.build.lib.analysis.BlazeDirectories;
import com.google.devtools.build.lib.bazel.repository.RepoDefinitionValue;
import com.google.devtools.build.lib.bazel.bzlmod.BazelLockFileValue;
import com.google.devtools.build.lib.cmdline.RepositoryName;
import com.google.devtools.build.lib.rules.repository.RepositoryDirectoryValue;
import com.google.devtools.build.lib.runtime.BlazeModule;
import com.google.devtools.build.lib.runtime.BlazeRuntime;
import com.google.devtools.build.lib.runtime.CommandEnvironment;
import com.google.devtools.build.lib.runtime.ServerBuilder;
import com.google.devtools.build.lib.runtime.WorkspaceBuilder;
import com.google.devtools.build.lib.skyframe.PrecomputedValue;
import com.google.devtools.build.lib.skyframe.RepositoryMappingValue;
import com.google.devtools.build.lib.skyframe.SequencedSkyframeExecutorFactory;
import com.google.devtools.build.lib.skyframe.SkyFunctions;
import com.google.devtools.build.lib.vfs.Root;
import com.google.devtools.build.skyframe.SkyFunction;
import com.google.devtools.build.skyframe.SkyFunctionException;
import com.google.devtools.build.skyframe.SkyFunctionName;
import com.google.devtools.common.options.OptionsParsingResult;
import java.io.IOException;
import java.util.HashMap;

public final class SelectedModule extends BlazeModule {
  private static final PrecomputedValue.Precomputed<SelectedGraph> SELECTED =
      new PrecomputedValue.Precomputed<>("struo_selected_graph_v1");

  @Override
  public ImmutableList<PrecomputedValue.Injected> getPrecomputedValues() {
    return ImmutableList.of(PrecomputedValue.injected(SELECTED, SelectedMain.selected));
  }

  @Override
  public void serverInit(OptionsParsingResult options, ServerBuilder builder) {
    builder.addCommands(new SelectedExtensionCommand());
  }

  @Override
  public void beforeCommand(CommandEnvironment environment) {
    if (environment.getCommandName().equals("aquery")) {
      SelectedMain.outcome.captureConfiguredOutputs(environment.getSkyframeExecutor());
    }
    environment.getEventBus().register(SelectedMain.outcome);
  }

  @Override
  public void workspaceInit(BlazeRuntime runtime, BlazeDirectories directories, WorkspaceBuilder builder) {
    builder.setSkyframeExecutorFactory((packages, filesystem, dirs, keys, status, diff, extra,
        syscalls, external, cache, receiver, bugs) -> {
      var functions = new HashMap<SkyFunctionName, SkyFunction>(extra);
      functions.put(SkyFunctions.BAZEL_DEP_GRAPH, (key, env) -> {
        var selected = SELECTED.get(env);
        return selected == null ? null : selected.graph();
      });
      functions.put(SkyFunctions.REPOSITORY_MAPPING, (key, env) -> {
        var selected = SELECTED.get(env);
        if (selected == null) return null;
        var name = ((RepositoryMappingValue.Key) key).repoName();
        if (name.equals(RepositoryName.BUILTINS)) {
          var tools = selected.graph().getCanonicalRepoNameLookup().get(RepositoryName.createUnvalidated("bazel_tools"));
          return tools == null ? RepositoryMappingValue.DEFAULT_VALUE_FOR_BUILTINS_REPO
              : RepositoryMappingValue.DEFAULT_VALUE_FOR_BUILTINS_REPO.withAdditionalMappings(selected.graph().getFullRepoMapping(tools));
        }
        var moduleKey = selected.graph().getCanonicalRepoNameLookup().get(name);
        if (moduleKey == null) {
          var mapping = selected.extensionMappings().get(name);
          if (mapping != null) return mapping;
          selected.demandExtension(name);
          return RepositoryMappingValue.NOT_FOUND_VALUE;
        }
        var module = selected.graph().getDepGraph().get(moduleKey);
        return RepositoryMappingValue.create(selected.graph().getFullRepoMapping(moduleKey),
            module.getName(), module.getVersion());
      });
      functions.put(SkyFunctions.REPOSITORY_DIRECTORY, (key, env) -> {
        var selected = SELECTED.get(env);
        if (selected == null) return null;
        var name = ((RepositoryDirectoryValue.Key) key).argument();
        var repo = selected.repositories().get(name);
        if (repo == null) {
          selected.demandExtension(name);
          return new RepositoryDirectoryValue.Failure("STRUO_REPOSITORY_UNDECLARED: " + name);
        }
        if (selected.repositoryEvaluation() != null && selected.repositoryEvaluation().name().equals(name)) {
          return extra.get(SkyFunctions.REPOSITORY_DIRECTORY).compute(key, env);
        }
        if (repo.state().equals("pending")) {
          SelectedMain.outcome.pending(name.getName(), repo.producer());
          throw failure(new SelectedOutcome.PendingRepositoryException(
              "STRUO_REPOSITORY_PENDING: " + name + " producer=" + repo.producer()));
        }
        return new RepositoryDirectoryValue.Success(
            Root.fromPath(dirs.getWorkspace().getFileSystem().getPath(repo.root())), true);
      });
      SkyFunction denied = (key, env) -> {
        throw failure(new IOException("STRUO_NATIVE_RESOLUTION_DENIED: " + key.functionName()));
      };
      for (var key : ImmutableList.of(SkyFunctions.BAZEL_MODULE_RESOLUTION, SkyFunctions.MODULE_FILE, SkyFunctions.BAZEL_FETCH_ALL,
          SkyFunctions.SINGLE_EXTENSION, SkyFunctions.SINGLE_EXTENSION_EVAL, SkyFunctions.SINGLE_EXTENSION_USAGES,
          SkyFunctions.MODULE_EXTENSION_REPO_MAPPING_ENTRIES, SkyFunctions.REGISTRY, SkyFunctions.REPO_SPEC,
          SkyFunctions.YANKED_VERSIONS, RepoDefinitionValue.REPO_DEFINITION)) functions.put(key, denied);
      for (var function : ImmutableList.of(SkyFunctions.SINGLE_EXTENSION,
          SkyFunctions.SINGLE_EXTENSION_EVAL, SkyFunctions.SINGLE_EXTENSION_USAGES)) {
        functions.put(function, (key, env) -> {
          if (SelectedMain.extension == null || !SelectedMain.extension.equals(key.argument())) {
            return denied.compute(key, env);
          }
          return extra.get(function).compute(key, env);
        });
      }
      functions.put(SkyFunctions.BAZEL_LOCK_FILE, (key, env) -> {
        if (SelectedMain.extension == null) return denied.compute(key, env);
        var selected = SELECTED.get(env);
        if (selected == null) return null;
        return key.equals(BazelLockFileValue.KEY) ? selected.extensionLockfile() : BazelLockFileValue.EMPTY_LOCKFILE;
      });
      functions.put(RepoDefinitionValue.REPO_DEFINITION, (key, env) -> {
        var selected = SELECTED.get(env);
        if (selected == null) return null;
        var evaluation = selected.repositoryEvaluation();
        if (evaluation == null || !evaluation.name().equals(((RepoDefinitionValue.Key) key).argument())) {
          return denied.compute(key, env);
        }
        return evaluation.compute(dirs, selected, env);
      });
      return new SequencedSkyframeExecutorFactory().create(packages, filesystem, dirs, keys, status,
          diff, ImmutableMap.copyOf(functions), syscalls, external, cache, receiver, bugs);
    });
  }

  private static SkyFunctionException failure(IOException cause) {
    return new SkyFunctionException(cause, SkyFunctionException.Transience.PERSISTENT) {};
  }
}
