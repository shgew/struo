package dev.struo.bazel;

import com.google.common.collect.ImmutableList;
import com.google.devtools.build.lib.bazel.bzlmod.GsonTypeAdapterUtil;
import com.google.devtools.build.lib.bazel.bzlmod.RepoSpec;
import com.google.devtools.build.lib.bazel.bzlmod.SingleExtensionValue;
import com.google.devtools.build.lib.bazel.commands.FetchCommand;
import com.google.devtools.build.lib.events.Event;
import com.google.devtools.build.lib.runtime.BlazeCommand;
import com.google.devtools.build.lib.runtime.BlazeCommandResult;
import com.google.devtools.build.lib.runtime.Command;
import com.google.devtools.build.lib.runtime.CommandEnvironment;
import com.google.devtools.build.lib.server.FailureDetails;
import com.google.devtools.build.lib.util.AbruptExitException;
import com.google.devtools.build.skyframe.EvaluationResult;
import com.google.devtools.build.skyframe.SkyValue;
import com.google.devtools.common.options.OptionsParsingResult;
import com.google.gson.JsonObject;

@Command(name = "selected-extension", buildPhase = Command.BuildPhase.LOADS,
    inheritsOptionsFrom = {FetchCommand.class}, usesConfigurationOptions = true,
    allowResidue = true, hidden = true, shortDescription = "Evaluate one selected module extension.",
    help = "Evaluates one declared module extension without selecting modules or fetching repositories.")
public final class SelectedExtensionCommand implements BlazeCommand {
  @Override
  public BlazeCommandResult exec(CommandEnvironment env, OptionsParsingResult options) {
    var matches = SelectedMain.selected.graph().getExtensionUniqueNames().entrySet().stream()
        .filter(entry -> options.getResidue().equals(ImmutableList.of(entry.getValue())))
        .toList();
    if (matches.size() != 1 || matches.getFirst().getKey().isInnate()) {
      return failure(env, "selected-extension requires exactly one declared regular extension unique name");
    }
    SelectedMain.extension = matches.getFirst().getKey();
    var key = SingleExtensionValue.key(SelectedMain.extension);
    try {
      env.syncPackageLoading(options);
      EvaluationResult<SkyValue> result = env.getSkyframeExecutor().evaluate(
          ImmutableList.of(key), false, 2, env.getReporter());
      if (result.hasError()) {
        env.getSkyframeExecutor().getCyclesReporter().reportCycles(
            result.getError().getCycleInfo(), key, env.getReporter());
        var error = result.getError().getException();
        return failure(env, error == null ? "selected extension evaluation failed" : error.getMessage());
      }
      var value = (SingleExtensionValue) result.get(key);
      var gson = GsonTypeAdapterUtil.LOCKFILE_GSON;
      var output = new JsonObject();
      output.addProperty("format", 1);
      output.addProperty("unique_name", matches.getFirst().getValue());
      output.add("extension", gson.toJsonTree(SelectedMain.extension));
      var specs = new JsonObject();
      var encodedSpecs = new JsonObject();
      for (var entry : value.generatedRepoSpecs().entrySet()) {
        specs.add(entry.getKey(), gson.toJsonTree(entry.getValue(), RepoSpec.class));
        encodedSpecs.addProperty(entry.getKey(), gson.toJson(entry.getValue(), RepoSpec.class));
      }
      output.add("generatedRepoSpecs", specs);
      output.add("repositorySpecsJson", encodedSpecs);
      var names = new JsonObject();
      for (var entry : value.canonicalRepoNameToInternalNames().entrySet()) {
        names.addProperty(entry.getKey().getName(), entry.getValue());
      }
      output.add("canonicalRepositories", names);
      value.lockFileInfo().ifPresent(info -> {
        var lock = new JsonObject();
        lock.addProperty("factor", info.extensionFactors().toString());
        lock.add("entry", gson.toJsonTree(info.moduleExtension()));
        output.add("lockFileInfo", lock);
      });
      output.add("facts", gson.toJsonTree(value.facts()));
      output.addProperty("factsVersion", value.factsVersion());
      env.getReporter().getOutErr().printOutLn(gson.toJson(output));
      return BlazeCommandResult.success();
    } catch (AbruptExitException error) {
      return BlazeCommandResult.detailedExitCode(error.getDetailedExitCode());
    } catch (InterruptedException error) {
      Thread.currentThread().interrupt();
      return failure(env, "selected extension evaluation interrupted");
    }
  }

  private static BlazeCommandResult failure(CommandEnvironment env, String message) {
    env.getReporter().handle(Event.error(message));
    return BlazeCommandResult.failureDetail(FailureDetails.FailureDetail.newBuilder()
        .setMessage(message).setFetchCommand(FailureDetails.FetchCommand.newBuilder()
            .setCode(FailureDetails.FetchCommand.Code.QUERY_EVALUATION_ERROR)).build());
  }
}
