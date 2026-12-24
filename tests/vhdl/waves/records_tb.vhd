-- Records the wave view has to show: one with a nested record and a memory
-- inside it, as a signal and as ports, and an array of records.
library ieee;
use ieee.std_logic_1164.all;
use ieee.numeric_std.all;

package records_pkg is
    type mem_t is array (0 to 1) of std_logic_vector(7 downto 0);
    type header_t is record
        id   : unsigned(3 downto 0);
        last : std_logic;
    end record;
    -- The nested record is in the middle, to see that the order is kept.
    type packet_t is record
        valid  : std_logic;
        header : header_t;
        data   : std_logic_vector(7 downto 0);
        store  : mem_t;
    end record;
    type packets_t is array (0 to 1) of packet_t;
    constant EMPTY : packet_t := ('0', (x"0", '0'), x"00", (others => x"00"));
end package records_pkg;

library ieee;
use ieee.std_logic_1164.all;
use ieee.numeric_std.all;
use work.records_pkg.all;

entity next_packet is
    port (
        clk    : in  std_logic;
        packet : in  packet_t;
        result : out packet_t := EMPTY
    );
end entity next_packet;

architecture rtl of next_packet is
begin
    process (clk)
    begin
        if rising_edge(clk) then
            result <= packet;
            result.header.id <= packet.header.id + 1;
        end if;
    end process;
end architecture rtl;

library ieee;
use ieee.std_logic_1164.all;
use ieee.numeric_std.all;
use work.records_pkg.all;

entity records_tb is
end entity records_tb;

architecture sim of records_tb is
    signal clk    : std_logic := '0';
    signal sent   : packet_t  := EMPTY;
    signal got    : packet_t  := EMPTY;
    signal queue  : packets_t := (others => EMPTY);
begin
    dut : entity work.next_packet port map (clk => clk, packet => sent, result => got);

    stimulus : process
    begin
        wait for 10 ns;
        sent <= ('1', (x"7", '1'), x"A5", (x"11", x"22"));
        queue(1).header.id <= x"3";
        wait for 10 ns;
        clk <= '1';
        wait for 10 ns;
        assert got.header.id = 8 and got.data = x"A5" severity failure;
        wait;
    end process;
end architecture sim;
