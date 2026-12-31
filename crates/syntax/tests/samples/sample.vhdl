-- 注釈
library ieee;
entity counter is
  port (clock : in std_logic);
end entity;
architecture rtl of counter is
  signal count : integer := 10;
begin
  process (clock) begin
    if clock = '1' then count <= count + 1; end if;
  end process;
end architecture;
