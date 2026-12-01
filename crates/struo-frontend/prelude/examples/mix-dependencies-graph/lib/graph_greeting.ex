defmodule GraphGreeting do
  @value GraphDependency.value() + 5
  def value, do: @value
end
