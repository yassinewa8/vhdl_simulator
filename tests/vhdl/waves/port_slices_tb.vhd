-- Ports connected to parts of a bus: a slice, a single bit, and a slice
-- of a port one level further down. Each must show its own part in the
-- waveform, not the whole bus.
library ieee;
use ieee.std_logic_1164.all;

entity nibble is
    port (
        whole : in  std_logic_vector(7 downto 0);
        one   : in  std_logic;
        low   : out std_logic_vector(3 downto 0)
    );
end entity nibble;

architecture rtl of nibble is
begin
    inner : block
        port (part : in std_logic_vector(3 downto 0));
        port map (part => whole(3 downto 0));
    begin
        low <= part;
    end block;
end architecture rtl;

library ieee;
use ieee.std_logic_1164.all;

entity port_slices_tb is
end entity port_slices_tb;

architecture sim of port_slices_tb is
    signal data   : std_logic_vector(15 downto 0) := x"12A5";
    signal result : std_logic_vector(7 downto 0);
begin
    high : entity work.nibble port map (data(15 downto 8), data(0), result(7 downto 4));
    low  : entity work.nibble port map (data(7 downto 0), data(1), result(3 downto 0));

    stimulus : process
    begin
        wait for 10 ns;
        data <= x"3C7E";
        wait for 10 ns;
        wait;
    end process;
end architecture sim;
