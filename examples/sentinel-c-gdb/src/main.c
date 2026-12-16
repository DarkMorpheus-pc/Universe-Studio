#include <stdio.h>

static int compute_checksum(const int *values, int count) {
    int sum = 0;
    for (int i = 0; i < count; ++i) {
        sum += values[i] * (i + 1);
    }
    return sum;
}

int main(void) {
    int packet[4] = {10, 20, 30, 40};
    int checksum = compute_checksum(packet, 4);
    printf("Sentinel C99 Checksum = %d\n", checksum);
    return 0;
}
