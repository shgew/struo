defmodule GraphGreeting.Project do
  use Mix.Project

  def project do
    [app: :graph_greeting, version: "0.1.0", deps: [{:graph_dependency, path: "dependency"}]]
  end
end
