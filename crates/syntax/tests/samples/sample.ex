# 注釈
defmodule App.Point do
  @moduledoc "説明"
  @limit 10
  defstruct x: 1.5, name: nil

  def area(%{x: x}) when x > 0 do
    max(x, @limit)
  end

  defp show(name), do: IO.puts("日本 #{name}")

  defmacro twice(value) do
    quote do: unquote(value) * 2
  end
end

defprotocol App.Shape do
  def edge(shape)
end

defimpl App.Shape, for: App.Point do
  def edge(_shape), do: :ok
end
