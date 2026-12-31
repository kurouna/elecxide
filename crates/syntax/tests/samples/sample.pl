#!/usr/bin/perl
# 注釈
use strict;
package App::Point;

my $limit = 10;
my %colors = (red => 1);

sub area {
    my ($self, $scale) = @_;
    return $limit * $scale if $scale =~ /^\d+$/;
}

=pod

説明

=cut

package main;
sub show { print "日本 $limit\n"; }
my $text = <<EOF;
本文
EOF
show();
