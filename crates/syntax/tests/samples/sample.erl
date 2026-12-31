%% 注釈
-module(app).
-export([area/1, show/1]).
-define(LIMIT, 10).
-record(point, {x = 1.5, name}).
-type color() :: red | green.

-spec area(#point{}) -> number().
area(#point{x = X}) when X > 0 -> max(X, ?LIMIT);
area(_) -> 0.

show(Name) ->
    io:format("日本 ~s~n", [Name]),
    case Name of
        undefined -> ok;
        _ -> error
    end.
